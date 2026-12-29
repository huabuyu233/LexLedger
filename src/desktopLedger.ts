import { invoke } from '@tauri-apps/api/core'
import type { Word, Book, Ledger } from './core/ledger'
import { defaultShortcuts, readShortcuts, type Shortcuts } from './core/shortcuts'
import type { Accent } from './core/lexicon'

type Reply<T> =
  | { apiVersion: number; ok: true; result: T }
  | { apiVersion: number; ok: false; error: { code: string; message: string } }
export async function desktopCall<T>(method: string, params: object = {}): Promise<T> {
  const raw = await invoke<string>('core_call', {
    request: JSON.stringify({ apiVersion: 1, method, params }),
  })
  const result = readReply<T>(raw)
  if (/^(answer|correct_answer|end_session|quick_browse|set_.*|toggle_.*|reset_book|delete_book|commit_import|import_book)$/.test(method) && (method !== 'quick_browse' || (params as {action?:string}).action !== 'resume'))
    window.dispatchEvent(new Event('lexledger-change'))
  return result
}
export function readReply<T>(raw: string): T {
  const reply: Reply<T> = JSON.parse(raw)
  if (reply.apiVersion !== 1) throw Error('学习核心版本不兼容')
  if (!reply.ok) throw Error(reply.error.message)
  return reply.result
}
export type Draft = {
  draftId: string
  name?: string
  total: number
  merged: number
  skipped: number
  logs: number
  samples: { word: string; meaning?: string }[]
}
export async function prepareFile(file: File) {
  if (file.size > 256 * 1024 * 1024) throw Error('请使用小于 256 MB 的文件。')
  const ext = file.name.split('.').pop()?.toLowerCase() || ''
  if (!['txt', 'tsv', 'csv', 'xlsx', 'json', 'apkg'].includes(ext)) throw Error('不支持此文件格式')
  return invoke<Draft>('prepare_file', new Uint8Array(await file.arrayBuffer()), {
    headers: { 'x-lexledger-extension': ext },
  })
}

type Details = ReturnType<Ledger['details']>
type View = Details & { number: number; wordId: string; anki: number[] }
type Task = { id: string; index: number; practice: boolean }
type Session = {
  id: string
  mode: 'main' | 'shuffled'
  fresh: number
  queue: Task[]
  past: (Task & { ok: boolean; locked: boolean })[]
}
type Summary = { remaining: number; completed: number; currentTaskId?: string }
type Prefs = {
  active: string
  dark: boolean
  hour: number
  shortcuts: Shortcuts
  accent: Accent
  motion: 'on' | 'off' | 'system'
}
type Page = { rows: View[]; total: number }
export type DisplayPage = { items: { w: Word; i: number }[]; total: number }
const clock = () => ({ nowMs: Date.now(), timezoneOffsetMinutes: -new Date().getTimezoneOffset() })

// A view cache, never an independent scheduler or writable data source.
export class DesktopLedger {
  books: Book[] = []
  active = ''
  dark = false
  hour = 4
  shortcuts: Shortcuts = { ...defaultShortcuts }
  accent: Accent = 'us'
  motion: Prefs['motion'] = 'on'
  session?: Session
  version = 0
  error = ''
  onChange = () => {}
  private views = new WeakMap<Word, Details>()
  private ids = new WeakMap<Word, string>()
  private counts = {
    due: 0,
    fresh: 0,
    practice: 0,
    graduated: 0,
    shuffledDue: 0,
    shuffledPractice: 0,
    shuffledNew: 0,
  }
  private tail = Promise.resolve()
  private pending = 0
  private failed: (() => Promise<void>)[] = []
  private epoch = 0
  get book() {
    return this.books.find((b) => b.id === this.active)
  }
  get saving() {
    return this.pending > 0
  }
  get canMarkPreviousWrong() {
    const a = this.session?.past.at(-1)
    return !!a?.ok && !a.locked
  }

  // Serializing operations also preserves Q/E then W when IPC is still in flight.
  private enqueue(work: () => Promise<void>) {
    this.pending++
    this.tail = this.tail
      .then(async () => {
        if (this.failed.length) {
          this.failed.push(work)
          return
        }
        try {
          await work()
          this.error = ''
        } catch (e) {
          this.error = String(e)
          this.failed.push(work)
        }
      })
      .finally(() => {
        this.pending--
        this.onChange()
      })
    return this.tail
  }
  async flush() {
    await this.tail
    for (const work of this.failed.splice(0)) this.enqueue(work)
    await this.tail
  }
  async load() {
    const settings = await desktopCall<Prefs>('get_settings')
    this.applyPrefs(settings)
    const { books } = await desktopCall<{ books: { id: string; name: string }[] }>('list_books')
    this.books = books.map(({ id, name }) => ({ id, name, words: [] }))
    this.session = undefined
    await this.loadIndex()
  }
  private applyPrefs(p: Prefs) {
    this.active = p.active
    this.hour = p.hour
    this.dark = p.dark
    this.accent = p.accent
    this.motion = p.motion
    this.shortcuts = readShortcuts(p.shortcuts)
  }
  private async loadIndex() {
    const book = this.book
    if (book) {
      const { rows } = await desktopCall<{ rows: [string, string, string, string | null][] }>(
        'get_book_index',
        { bookId: book.id },
      )
      book.words = rows.map(([id, word, unit, phonetic]) => {
        const w = { word, key: word, unit, phonetic: phonetic ?? undefined }
        this.ids.set(w, id)
        return w
      })
      await this.refreshPlan()
    }
    this.version++
    this.epoch++
  }
  private async refreshPlan() {
    this.counts = await desktopCall('plan_study', { bookId: this.active, ...clock() })
  }
  plan() {
    const c = this.counts
    return {
      fresh: { length: c.fresh },
      due: { length: c.due },
      practice: { length: c.practice },
      graduated: c.graduated,
      shuffledDue: c.shuffledDue,
      shuffledPractice: c.shuffledPractice,
      shuffledNew: c.shuffledNew,
    }
  }
  private cache(book: Book, row: View) {
    const w = book.words[row.number - 1]
    if (!w || this.ids.get(w) !== row.wordId) throw Error('词书已变更，请重新加载')
    w.anki = row.anki
    this.views.set(w, {
      ...row,
      meaning: row.meaning ?? '',
      note: row.note ?? '',
      original: row.original ?? '',
    })
    return { w, i: row.number - 1 }
  }
  details(w: Word): Details {
    return (
      this.views.get(w) ?? {
        meaning: '',
        original: '',
        phonetic: '',
        label: '',
        note: '',
        selected: undefined,
        us: undefined,
        uk: undefined,
        wikiTitle: undefined,
      }
    )
  }
  pronunciationTarget(w?: Word) {
    const wordId = w && this.ids.get(w)
    return wordId && this.active ? { bookId: this.active, wordId } : undefined
  }
  async page(params: object, signal: AbortSignal): Promise<DisplayPage | undefined> {
    const book = this.book!
    const epoch = this.epoch
    const page = await desktopCall<Page>('query_words', { bookId: book.id, ...params })
    if (signal.aborted || this.book !== book || epoch !== this.epoch) return
    return { items: page.rows.map((r) => this.cache(book, r)), total: page.total }
  }
  async commit(draftId: string, name: string, includeAnki: boolean) {
    await this.flush()
    if (this.error) throw Error(this.error)
    await desktopCall('commit_import', { draftId, name, includeAnki })
    await this.load()
    this.onChange()
  }
  select(id: string) {
    return this.enqueue(async () => {
      await desktopCall('select_book', { bookId: id })
      await this.load()
    })
  }
  resetBook(id = this.active) {
    return this.enqueue(async () => {
      if (this.session) {
        await desktopCall('end_session', { sessionId: this.session.id })
        this.session = undefined
      }
      await desktopCall('reset_book', { bookId: id })
      await this.load()
    })
  }
  deleteBook(id = this.active) {
    return this.enqueue(async () => {
      if (this.session) {
        await desktopCall('end_session', { sessionId: this.session.id })
        this.session = undefined
      }
      await desktopCall('delete_book', { bookId: id })
      await this.load()
    })
  }
  private update(changes: Partial<Prefs>) {
    return this.enqueue(async () => {
      this.applyPrefs(await desktopCall<Prefs>('update_settings', { changes }))
      if (changes.hour !== undefined && this.book) await this.refreshPlan()
      if (changes.accent && this.session)
        await this.window(Math.max(0, this.session.past.length - 12), 40)
      this.version++
    })
  }
  preferences(hour: number, dark: boolean) {
    return this.update({ hour, dark })
  }
  setAccent(accent: Accent) {
    return this.update({ accent })
  }
  setMotion(motion: Prefs['motion']) {
    return this.update({ motion })
  }
  setShortcuts(shortcuts: Shortcuts) {
    return this.update({ shortcuts })
  }

  edit(w: Word, field: 'note' | 'definition', value: string) {
    const d = this.details(w)
    if (field === 'note') d.note = value
    else d.meaning = value || d.original
    return this.enqueue(async () => {
      await desktopCall('set_personal', { wordKey: w.key, field, value })
    })
  }
  star(w: Word) {
    const bookId = this.active,
      wordId = this.ids.get(w)
    const starred = !this.details(w).star
    this.details(w).star = starred
    return this.enqueue(async () => {
      await desktopCall('set_star', { bookId, wordId, starred })
      this.details(w).star = starred
      this.version++
    })
  }
  toggleCut(w: Word) {
    const cut = !this.details(w).cut
    return this.enqueue(async () => {
      await desktopCall('set_cut', { wordKey: w.key, cut })
      this.details(w).cut = cut
      if (this.session) await this.indexSession(this.session.id)
      else await this.refreshPlan()
      this.version++
    })
  }
  async exportData() {
    await this.flush()
    return JSON.stringify(await desktopCall('export_data'))
  }
  start(_now?: Date, mode: Session['mode'] = 'main') {
    return this.enqueue(async () => {
      const summary = await desktopCall<{ id: string }>('start_session', {
        bookId: this.active,
        mode,
        ...clock(),
      })
      await this.indexSession(summary.id)
    })
  }
  end() {
    return this.enqueue(async () => {
      if (this.session) await desktopCall('end_session', { sessionId: this.session.id })
      this.session = undefined
      this.epoch++
      this.version++
      await this.refreshPlan()
    })
  }
  private async indexSession(sessionId: string) {
    const s = await desktopCall<Session>('get_session_index', { sessionId })
    this.session = s
    this.epoch++
    await this.window(Math.max(0, s.past.length - 12), 40)
  }
  async window(offset: number, limit: number) {
    const s = this.session,
      book = this.book,
      epoch = this.epoch
    if (!s || !book) return
    const { rows } = await desktopCall<{ rows: { position: number; word: View }[] }>(
      'get_session_window',
      { sessionId: s.id, offset, limit },
    )
    if (this.session !== s || this.epoch !== epoch) return
    for (const { position, word } of rows) {
      // A pending retry can point to the same word as a revealed row.
      if (position >= s.past.length && this.views.get(book.words[word.number - 1])?.history?.length)
        continue
      this.cache(book, word)
    }
  }
  grade(ok: boolean) {
    const task = this.session?.queue[0]
    if (!task) return
    const atMs = Date.now()
    return this.enqueue(async () => {
      const s = this.session
      if (!s || s.queue[0]?.id !== task.id) return
      const result = await desktopCall<Summary>('answer', {
        sessionId: s.id,
        taskId: task.id,
        ok,
        atMs,
      })
      if (result.remaining !== s.queue.length - 1 || result.completed !== s.past.length + 1) {
        await this.indexSession(s.id)
      } else {
        if (!task.practice && !this.details(this.book!.words[task.index]).card) s.fresh--
        s.past.push({ ...task, ok, locked: false })
        s.queue.shift()
        this.epoch++
        await this.window(s.past.length - 1, 3)
      }
      this.version++
    })
  }
  markPreviousWrong() {
    return this.changeAnswer(undefined, true)
  }
  correct(index?: number) {
    return this.changeAnswer(index, false)
  }
  private changeAnswer(index: number | undefined, wrongOnly: boolean) {
    return this.enqueue(async () => {
      const s = this.session
      if (!s) return
      const a = s.past[index ?? s.past.length - 1]
      if (!a || a.locked || (wrongOnly && !a.ok)) return
      await desktopCall('correct_answer', { sessionId: s.id, answerId: a.id, ok: !a.ok })
      await this.indexSession(s.id)
      this.version++
    })
  }
}
