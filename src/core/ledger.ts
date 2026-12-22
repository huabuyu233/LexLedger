import { createEmptyCard, fsrs, Rating, type Card } from 'ts-fsrs'
import { Lexicon, type Accent, type Lookup, type Reading } from './lexicon.ts'
import type { Batch, Store } from './store.ts'
import { defaultShortcuts, readShortcuts, type Shortcuts } from './shortcuts.ts'

export type Entry = {
  word: string
  meaning?: string
  phonetic?: string
  us?: string
  uk?: string
  note?: string
  unit?: string
  anki?: number[]
}
export type Word = Entry & { key: string; unit: string }
export type Book = { id: string; name: string; words: Word[] }
type Personal = { definition?: string; note?: string; cut?: boolean }
type Log = { ok: boolean; at: number; practice: boolean }
type Progress = { star?: boolean; card?: Card; history?: Log[]; retry?: number }
type Review = { index: number; practice: boolean }
type Answer = Review & Log & { before?: Card; logIndex: number; locked?: boolean }
type Session = { book: string; queue: Review[]; past: Answer[]; fresh: number }
function schedule(before: Card | undefined, at: number, ok: boolean) {
  const date = new Date(at)
  return scheduler.next(before || createEmptyCard(date), date, ok ? Rating.Good : Rating.Again).card
}
const scheduler = fsrs({ enable_fuzz: false, enable_short_term: false })
export const keyOf = (word: string) => word.normalize('NFC').trim().replace(/\s+/g, ' ')
const studyDay = (date: Date, hour: number) =>
  new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate() - (date.getHours() < hour ? 1 : 0),
  ).getTime()
const progressId = (book: string, key: string) => 'p:' + book + ':' + key
export function normalize(rows: Entry[]) {
  const map = new Map<string, Word>(),
    definitions = new Map<string, Set<string>>()
  for (const row of rows) {
    const key = keyOf(row.word)
    if (!key) continue
    if (!map.has(key)) {
      map.set(key, {
        ...row,
        word: key,
        key,
        unit: row.unit?.trim() || 'List ' + (Math.floor(map.size / 80) + 1),
      })
      definitions.set(key, new Set())
    }
    const word = map.get(key)!
    word.phonetic ||= row.phonetic
    word.us ||= row.us
    word.uk ||= row.uk
    word.note ||= row.note
    if (word.anki !== row.anki && row.anki) word.anki = [...(word.anki || []), ...row.anki]
    if (row.meaning?.trim()) definitions.get(key)!.add(row.meaning.trim())
  }
  return Array.from(map.values(), (w) => ({ ...w, meaning: [...definitions.get(w.key)!].join('、') }))
}

export class Ledger {
  private store: Store
  private revision = 0
  private tail = Promise.resolve()
  private writing = false
  get saving() {
    return this.writing || this.dirty.size > 0
  }
  private dirty = new Set<string>()
  private words = new Map<string, Personal>()
  private states = new Map<string, Progress>()
  private dict: Lexicon
  private cached = new WeakMap<Word, Lookup>()
  accent: Accent = 'us'
  shortcuts: Shortcuts = { ...defaultShortcuts }
  books: Book[] = []
  active = ''
  version = 0
  hour = 4
  dark = false
  motion: 'on' | 'system' | 'off' = 'on'
  session?: Session
  error = ''
  onChange = () => {}
  constructor(store: Store, lexicon: string | Lexicon) {
    this.store = store
    this.dict = typeof lexicon === 'string' ? new Lexicon(lexicon) : lexicon
  }
  async load() {
    const [revision, values] = await this.store.read()
    this.revision = revision
    let order: string[] = []
    for (const [id, data] of values) {
      const v = JSON.parse(data)
      if (id === 'prefs') {
        this.active = v.active
        this.dark = v.dark
        this.motion = v.motion === 'system' || v.motion === 'off' ? v.motion : 'on'
        this.hour = v.hour
        this.accent = v.accent === 'uk' ? 'uk' : 'us'
        this.shortcuts = readShortcuts(v.shortcuts)
        order = v.order
      }
      if (id.startsWith('b:')) this.books.push(v)
      if (id.startsWith('w:')) this.words.set(id.slice(2), v)
      if (id.startsWith('p:')) this.states.set(id, v)
    }
    this.books.sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id))
    this.active = this.book?.id || this.books[0]?.id || ''
  }
  get book() {
    return this.books.find((b) => b.id === this.active)
  }
  private item(id: string) {
    if (id === 'prefs')
      return {
        active: this.active,
        dark: this.dark,
        motion: this.motion,
        accent: this.accent,
        shortcuts: this.shortcuts,
        hour: this.hour,
        order: this.books.map((b) => b.id),
      }
    if (id.startsWith('b:')) return this.books.find((b) => b.id === id.slice(2))
    return id.startsWith('w:') ? this.words.get(id.slice(2)) : this.states.get(id)
  }
  private save(...ids: string[]) {
    if (ids.some((i) => !i.startsWith('w:')) || ids.length > 1) this.version++
    for (const id of ids) this.dirty.add(id)
    this.tail = this.tail.then(async () => {
      if (!this.dirty.size) return
      const keys = [...this.dirty]
      const batch: Batch = keys.map((k) => [k, JSON.stringify(this.item(k))])
      this.dirty.clear()
      this.writing = true
      try {
        this.revision = await this.store.commit(this.revision, batch)
        this.error = ''
      } catch (e) {
        keys.forEach((k) => this.dirty.add(k))
        this.error = String(e)
      }
      this.writing = false
      this.onChange()
    })
    this.onChange()
    return this.tail
  }
  flush() {
    return this.save()
  }
  exportData() {
    return JSON.stringify({
      version: 1,
      motion: this.motion,
      accent: this.accent,
      shortcuts: this.shortcuts,
      books: this.books,
      personal: Object.fromEntries(this.words),
      progress: Object.fromEntries(this.states),
      hour: this.hour,
    })
  }
  add(name: string, rows: Entry[]) {
    const words = normalize(rows)
    if (!words.length) throw Error('没有识别到英文词目，请检查文件或列名。')
    const id = crypto.randomUUID(),
      changed: string[] = []
    for (const w of words)
      if (w.note && this.words.get(w.key)?.note === undefined) {
        this.words.set(w.key, { ...this.words.get(w.key), note: w.note })
        changed.push('w:' + w.key)
      }
    this.books.unshift({ id, name: name.trim() || '未命名词书', words })
    this.active = id
    this.session = undefined
    return this.save('prefs', 'b:' + id, ...changed)
  }
  select(id: string) {
    this.active = id
    this.end()
    return this.save('prefs')
  }
  preferences(hour: number, dark: boolean) {
    this.hour = hour
    this.dark = dark
    return this.save('prefs')
  }
  setShortcuts(keys: Shortcuts) {
    this.shortcuts = readShortcuts(keys)
    return this.save('prefs')
  }
  setMotion(value: 'on' | 'system' | 'off') {
    this.motion = value
    return this.save('prefs')
  }
  setAccent(accent: Accent) {
    this.accent = accent
    return this.save('prefs')
  }
  details(w: Word) {
    const custom = this.words.get(w.key) || {},
      p = this.states.get(progressId(this.active, w.key)) || {}
    let fallback = this.cached.get(w)
    if (!fallback) {
      fallback = this.dict.lookup(w.key)
      this.cached.set(w, fallback)
    }
    const original = w.meaning || fallback.meaning || ''
    const us: Reading | undefined = w.us ? { ipa: w.us, source: 'book' } : fallback.us
    const uk: Reading | undefined = w.uk ? { ipa: w.uk, source: 'book' } : fallback.uk
    const selected = this.accent === 'us' ? us : uk
    const neutral: Reading | undefined = w.phonetic
      ? { ipa: w.phonetic, source: 'book' }
      : fallback.neutral
    const display = selected ?? neutral
    return {
      ...p,
      ...custom,
      original,
      meaning: custom.definition || original,
      phonetic: display?.ipa.split('、')[0] ?? '',
      label: selected
        ? (this.accent === 'us' ? '美' : '英') + (selected.source === 'rule' ? '·估' : '')
        : neutral
          ? w.phonetic
            ? '原'
            : '通用'
          : '',
      selected: display,
      us,
      uk,
      wikiTitle: fallback.wikiTitle,
      note: custom.note ?? '',
    }
  }
  edit(w: Word, field: 'definition' | 'note', value: string) {
    this.words.set(w.key, { ...this.words.get(w.key), [field]: value })
    return this.save('w:' + w.key)
  }
  star(w: Word) {
    const id = progressId(this.active, w.key),
      p = this.states.get(id) || {}
    this.states.set(id, { ...p, star: !p.star })
    return this.save(id)
  }
  toggleCut(w: Word) {
    this.version++
    const cut = !this.words.get(w.key)?.cut,
      ids = ['w:' + w.key]
    this.words.set(w.key, { ...this.words.get(w.key), cut })
    for (const book of this.books) {
      const id = progressId(book.id, w.key),
        p = this.states.get(id)
      if (!p) continue
      this.states.set(id, { ...p, retry: undefined, card: cut ? p.card : undefined })
      ids.push(id)
    }
    if (this.session) {
      if (
        this.session.queue.some((q) => !q.practice && this.book!.words[q.index].key === w.key) &&
        !this.states.get(progressId(this.active, w.key))?.card
      )
        this.session.fresh--
      this.session.queue = this.session.queue.filter((q) => this.book!.words[q.index].key !== w.key)
      for (const a of this.session.past) if (this.book!.words[a.index].key === w.key) a.locked = true
    }
    return this.save(...ids)
  }
  plan(now = new Date()) {
    const today = studyDay(now, this.hour)
    const due: Review[] = [],
      fresh: Review[] = [],
      practice: Review[] = []
    this.book?.words.forEach((w, index) => {
      if (this.words.get(w.key)?.cut) return
      const p = this.states.get(progressId(this.active, w.key))
      if (!p?.card) fresh.push({ index, practice: false })
      else if (studyDay(new Date(p.card.due), this.hour) <= today) due.push({ index, practice: false })
      else if (p.retry) practice.push({ index, practice: true })
    })
    return { due, fresh, practice }
  }
  start(now = new Date()) {
    const { due, fresh, practice } = this.plan(now)
    this.session = {
      book: this.active,
      queue: [...due, ...practice, ...fresh],
      past: [],
      fresh: fresh.length,
    }
    this.onChange()
  }
  end() {
    this.session = undefined
    this.onChange()
  }
  grade(ok: boolean, at = Date.now()) {
    const s = this.session,
      q = s?.queue[0]
    if (!s || !q) return
    const w = this.book!.words[q.index],
      key = w.key,
      id = progressId(this.active, key)
    const p = this.states.get(id) || {}
    const log = { ok, at, practice: q.practice }
    const next: Progress = { ...p, history: [...(p.history || []), log], retry: undefined }
    if (!q.practice) {
      next.card = schedule(p.card, at, ok)
      if (!ok) next.retry = at
    }
    const answer: Answer = { ...q, ...log, before: p.card, logIndex: p.history?.length ?? 0 }
    s.queue.shift()
    if (next.retry) s.queue.splice(Math.min(3, s.queue.length), 0, { index: q.index, practice: true })
    if (!q.practice && !p.card) s.fresh--
    s.past.push(answer)
    this.states.set(id, next)
    return this.save(id)
  }
  get canMarkPreviousWrong() {
    const last = this.session?.past.at(-1)
    return !!last?.ok && !last.locked
  }
  markPreviousWrong() {
    if (this.canMarkPreviousWrong) return this.correct()
  }
  correct(index = (this.session?.past.length ?? 0) - 1) {
    const s = this.session,
      a = s?.past[index]
    if (!s || !a || a.locked || index < s.past.length - 6) return
    const id = progressId(s.book, this.book!.words[a.index].key)
    const state = this.states.get(id)
    if (!state?.history) return
    const history = state.history.slice(),
      ok = !a.ok
    history[a.logIndex] = { ...history[a.logIndex], ok }
    const next = { ...state, history }
    // Restore the pre-answer card without rolling back edits, stars or other words.
    if (!a.practice) {
      next.card = schedule(a.before, a.at, ok)
      s.queue = s.queue.filter((q) => q.index !== a.index)
      const alreadyPracticed = history.length > a.logIndex + 1
      next.retry = ok || alreadyPracticed ? undefined : a.at
      if (next.retry !== undefined) {
        const since = s.past.length - 1 - index
        s.queue.splice(Math.max(0, 3 - since), 0, { index: a.index, practice: true })
      }
    }
    a.ok = ok
    this.states.set(id, next)
    return this.save(id)
  }
}
