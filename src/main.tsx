import { flushSync } from 'react-dom'
import { useStudyWindow, rowHeight } from './studyWindow'
import { DataDirectorySettings } from './DataDirectorySettings'
import { createRoot } from 'react-dom/client'
import {
  useLayoutEffect,
  useEffect,
  useState,
  useRef,
  useMemo,
  useReducer,
  memo,
  type ReactNode,
} from 'react'
import {
  BookMarked,
  LibraryBig,
  Plus,
  Upload,
  ArrowRight,
  X,
  Star,
  Scissors,
  Undo2,
  Search,
  Sun,
  Moon,
  ChevronDown,
  History,
  Settings2,
  RotateCcw,
  FileUp,
  BookOpen,
  PanelLeft,
  LogOut,
  Keyboard,
  ChevronLeft,
  ChevronRight,
  Feather,
  ClipboardList,
} from 'lucide-react'
import {
  db,
  initialize,
  licenses,
  sources,
  desktop,
  parseFile,
  parseText,
  normalize,
  actions,
  defaultShortcuts,
  type Action,
  type Word,
  type Entry,
} from './apiClient'
import './style.css'

const root = createRoot(document.getElementById('root')!)
const when = (t: number) => new Date(t).toLocaleString('zh-CN', { hour12: false })
const date = (d: Date) => new Date(d).toLocaleDateString('zh-CN')
function Modal({ close, title, children }: { close: () => void; title: string; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    ref.current?.showModal()
  }, [])
  return (
    <dialog
      aria-label={title}
      ref={ref}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
    >
      <header>
        <h2>{title}</h2>
        <button aria-label="关闭" title="关闭" onClick={close}>
          <X />
        </button>
      </header>
      {children}
    </dialog>
  )
}
function Importer({ done }: { done: () => void }) {
  const [name, N] = useState(''),
    [content, T] = useState(''),
    [error, E] = useState(''),
    [busy, B] = useState(false),
    [include, H] = useState(false)
  const [input, I] = useState<{ rows: Entry[]; skipped: number; file?: string }>({
    rows: [],
    skipped: 0,
  })
  const fileRef = useRef<HTMLInputElement>(null)
  const preview = useMemo(() => normalize(input.rows), [input])
  const logs = useMemo(() => preview.reduce((n, w) => n + (w.anki?.length || 0), 0), [preview])
  async function read(f?: File) {
    if (!f || busy) return
    B(true)
    E('')
    H(false)
    T('')
    I({ rows: [], skipped: 0 })
    try {
      const parsed = await parseFile(f)
      I({ ...parsed, file: f.name })
      N(f.name.replace(/\.[^.]*$/, ''))
    } catch (e) {
      E('文件读取失败。' + String(e))
    } finally {
      B(false)
    }
  }
  function paste(s: string) {
    T(s)
    E('')
    H(false)
    try {
      I({ rows: parseText(s), skipped: 0 })
    } catch {
      E('请检查粘贴的内容和分隔符。')
      I({ rows: [], skipped: 0 })
    }
  }
  async function save() {
    B(true)
    try {
      await db.add(
        name || '我的词书 ' + (db.books.length + 1),
        include ? preview : preview.map((w) => ({ ...w, anki: undefined })),
      )
      done()
    } catch (e) {
      E(String(e))
    } finally {
      B(false)
    }
  }
  return (
    <section className="importer">
      <input
        ref={fileRef}
        type="file"
        hidden
        accept=".txt,.csv,.tsv,.json,.xlsx,.apkg"
        onChange={(e) => {
          read(e.target.files?.[0])
          e.target.value = ''
        }}
      />
      <div className="source">
        <button
          className="drop"
          disabled={busy}
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault()
            read(e.dataTransfer.files[0])
          }}
          onClick={() => fileRef.current?.click()}
        >
          <span className="sheet">
            <FileUp size={26} />
          </span>
          <b>{busy ? '处理中…' : input.file || '选择文件或拖到这里'}</b>
          <small>TXT · CSV · TSV · XLSX · JSON · APKG</small>
        </button>
        <div className="or">或</div>
        <label className="paste">
          <span>
            <ClipboardList /> 粘贴词表
          </span>
          <textarea
            spellCheck={false}
            disabled={busy}
            aria-label="粘贴词表"
            placeholder={'每行一个单词或短语，也可直接粘贴表格\n\nflee\ntake off\nkeep in mind'}
            value={content}
            onChange={(e) => paste(e.target.value)}
          />
        </label>
      </div>
      <p className="hint">表格首行可用「单词、释义、音标、助记、章节」作列名。纯文本用 # 标记章节。</p>
      {!!preview.length && (
        <div className="preview">
          <strong>预览 · {preview.length} 词</strong>　合并 {input.rows.length - preview.length} 条重复项
          {input.skipped > 0 && '，跳过 ' + input.skipped + ' 条'}
          {preview.slice(0, 3).map((w) => (
            <div key={w.key}>
              <b>{w.word}</b>
              <span>{w.meaning || db.details(w).meaning || '暂无释义'}</span>
            </div>
          ))}
          {logs > 0 && (
            <label>
              <input type="checkbox" checked={include} onChange={(e) => H(e.target.checked)} /> 导入{' '}
              {logs} 条 Anki 历史（可能来自分享者，仅供查阅）
            </label>
          )}
        </div>
      )}
      {(error || (input.file && !preview.length)) && (
        <p className="error">{error || '没有可导入的词条，请检查英文列或卡片内容。'}</p>
      )}
      <div className="actions">
        <label>
          词书名称
          <input
            value={name}
            onChange={(e) => N(e.target.value)}
            maxLength={80}
            placeholder={'我的词书 ' + (db.books.length + 1)}
          />
        </label>
        <button className="primary" disabled={busy || !preview.length} onClick={save}>
          新建词书 <ArrowRight />
        </button>
      </div>
    </section>
  )
}
function Editor({
  word,
  field,
  value,
  placeholder,
  focus,
}: {
  word: Word
  field: 'definition' | 'note'
  value: string
  placeholder: string
  focus?: boolean
}) {
  const [text, set] = useState(value)
  const ref = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    if (ref.current !== document.activeElement) set(value)
  }, [value])
  useEffect(() => {
    const el = ref.current!
    el.style.height = 'auto'
    el.style.height = Math.max(32, el.scrollHeight) + 'px'
  }, [text])
  return (
    <textarea
      ref={ref}
      autoFocus={focus}
      rows={1}
      className="cell"
      data-field={field}
      title={field === 'definition' ? '全局自定义释义，清空恢复原义' : '私人助记，所有词书共享'}
      aria-label={word.word + (field === 'note' ? '助记' : '释义')}
      placeholder={placeholder}
      value={text}
      onChange={(e) => {
        set(e.target.value)
        if (!(e.nativeEvent as InputEvent).isComposing) db.edit(word, field, e.target.value)
      }}
      onCompositionEnd={(e) => {
        set(e.currentTarget.value)
        db.edit(word, field, e.currentTarget.value)
      }}
      onBlur={(e) => {
        if (e.target.value !== value) db.edit(word, field, e.target.value)
        if (!e.target.value && field === 'definition') set(db.details(word).meaning)
      }}
      onKeyDown={(e) => {
        if (!e.nativeEvent.isComposing && (e.key === 'Escape' || (e.key === 'Enter' && e.ctrlKey)))
          e.currentTarget.blur()
      }}
    />
  )
}
type SelectWord = (word: Word) => void
const Row = memo(function Row({
  w,
  i,
  show,
  mode = 'read',
  ok,
  revision,
  answerIndex,
}: {
  w: Word
  i: number
  show: SelectWord
  mode?: 'read' | 'answer' | 'active' | 'hidden'
  ok?: boolean
  revision: string
  answerIndex?: number
}) {
  const d = db.details(w),
    mask = mode === 'active' || mode === 'hidden',
    hist = d.history || []
  return (
    <div className={'row ' + mode + (d.cut ? ' cut' : '')} role="row" data-word={w.word}>
      <span className="num">{i + 1}</span>
      <div className="term">
        <strong>{w.word}</strong>
        {d.selected && (
          <small title={sources[d.selected.source] + ' · ' + d.selected.ipa}>
            <span className="ipa-label">{d.label}</span> {d.phonetic}
          </small>
        )}
      </div>
      {mask ? (
        <>
          <div className="mask" />
          <div className="mask short" />
        </>
      ) : (
        <>
          <Editor word={w} field="definition" value={d.meaning} placeholder="补充释义" />
          <Editor word={w} field="note" value={d.note} placeholder="写助记" />
        </>
      )}
      <div className="marks">
        {mode === 'active' ? (
          <div className="grade">
            <button title={'忘了 ' + db.shortcuts.wrong} onClick={() => db.grade(false)}>
              忘了 <kbd>{db.shortcuts.wrong}</kbd>
            </button>
            <button title={'记得 ' + db.shortcuts.right} onClick={() => db.grade(true)}>
              记得 <kbd>{db.shortcuts.right}</kbd>
            </button>
          </div>
        ) : mode === 'answer' ? (
          <button
            disabled={answerIndex === undefined}
            title="改判此词"
            className={ok ? 'good' : 'bad'}
            onClick={() => db.correct(answerIndex)}
          >
            {ok ? '✓ 记得' : '✕ 忘了'} <Undo2 />
          </button>
        ) : (
          mode === 'read' && (
            <button title="打卡历史" onClick={() => show(w)}>
              {hist.slice(-5).map((h, j) => (
                <i key={j} className={h.ok ? 'good' : 'bad'} title={when(h.at)}>
                  {h.ok ? '✓' : '×'}
                </i>
              ))}
              {!hist.length && <span>{w.anki?.length ? 'Anki' : '未学习'}</span>}
              <History />
            </button>
          )
        )}
      </div>
      <div className="tools">
        {mode !== 'hidden' && (
          <>
            <button
              aria-pressed={!!d.star}
              title={d.star ? '取消标星' : '标星'}
              onClick={() => db.star(w)}
            >
              <Star className={d.star ? 'star' : ''} />
            </button>
            <button
              title={d.cut ? '全局复活，重置所有词书的记忆曲线' : '全局斩，所有词书都跳过此词'}
              onClick={() => db.toggleCut(w)}
            >
              {d.cut ? <RotateCcw /> : '斩'}
            </button>
          </>
        )}
      </div>
    </div>
  )
})
function rowState(w: Word) {
  const d = db.details(w)
  return JSON.stringify([
    db.accent,
    db.shortcuts.wrong,
    db.shortcuts.right,
    d.history?.length,
    d.star,
    d.cut,
    d.meaning,
    d.note,
    d.card?.due,
  ])
}
const keyLabels: Record<Action, string> = {
  wrong: '忘了',
  previous: '上一词改错',
  right: '记得',
  star: '标星',
  note: '补记上一词',
}
function shortcutKey(e: KeyboardEvent) {
  if (e.isComposing || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || e.repeat) return
  if (/^[a-zA-Z0-9]$/.test(e.key)) return e.key.toUpperCase()
}
function KeySettings() {
  const [editing, setEditing] = useState<Action | null>(null)
  const [message, setMessage] = useState('')
  return (
    <section className="key-settings">
      <div className="actions">
        <Keyboard /> <strong>背诵快捷键</strong>
        <button
          className="right"
          onClick={() => {
            db.setShortcuts(defaultShortcuts)
            setMessage('已恢复默认快捷键')
          }}
        >
          <RotateCcw />
          恢复默认
        </button>
      </div>
      <div className="key-grid">
        {actions.map((action) => (
          <button
            key={action}
            aria-label={'设置快捷键 ' + keyLabels[action]}
            aria-pressed={editing === action}
            onClick={() => {
              setMessage('')
              setEditing(editing === action ? null : action)
            }}
            onBlur={() => setEditing(null)}
            onKeyDown={(e) => {
              if (editing !== action || e.key === 'Tab') return
              e.preventDefault()
              e.stopPropagation()
              if (e.key === 'Escape') {
                setEditing(null)
                return
              }
              const key = shortcutKey(e.nativeEvent)
              if (!key) return
              const other = actions.find((a) => a !== action && db.shortcuts[a] === key)
              const keys = { ...db.shortcuts, [action]: key }
              if (other) keys[other] = db.shortcuts[action]
              db.setShortcuts(keys)
              setEditing(null)
              setMessage(
                other ? '已交换「' + keyLabels[action] + '」和「' + keyLabels[other] + '」的按键' : '',
              )
            }}
          >
            {keyLabels[action]} <kbd>{editing === action ? '…' : db.shortcuts[action]}</kbd>
          </button>
        ))}
      </div>
      <small role="status">
        {editing
          ? '请按一个字母或数字，已占用的按键会互换。按 Esc 取消。'
          : message || '点击操作后按字母或数字即可更改，重复按键自动互换。Esc 固定退出背诵。'}
      </small>
    </section>
  )
}
function changeMode(study: boolean, animated: boolean) {
  const commit = () => (study ? db.start() : db.end())
  if (!animated || !document.startViewTransition) {
    commit()
    return
  }
  const html = document.documentElement
  html.dataset.switching = study ? 'study' : 'browse'
  const transition = document.startViewTransition(() => flushSync(commit))
  transition.finished.finally(() => {
    if (!!db.session === study) delete html.dataset.switching
  })
}

function Study({
  show,
  openSettings,
  animated,
  units,
  jump,
}: {
  show: SelectWord
  openSettings: () => void
  animated: boolean
  units: string[]
  jump: { unit: string } | null
}) {
  const s = db.session!,
    book = db.book!,
    q = s.queue[0]
  const word = q && book.words[q.index]
  const view = useStudyWindow(animated, jump)
  const cursor = s.past.length
  const chapterNumbers = useMemo(() => new Map(units.map((u, i) => [u, i + 1])), [units])
  const [focusNote, requestNote] = useState(false)
  useLayoutEffect(() => {
    if (focusNote) {
      view.stage.current
        ?.querySelector<HTMLTextAreaElement>('[data-pos="' + (cursor - 1) + '"] [data-field=note]')
        ?.focus()
      requestNote(false)
    }
  }, [focusNote, cursor])
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if (
        e.defaultPrevented ||
        document.querySelector('dialog[open]') ||
        (e.target as HTMLElement).matches('input,textarea,select')
      )
        return
      if (e.key === 'Escape' && !e.isComposing && !e.repeat) {
        changeMode(false, animated)
        return
      }
      switch (shortcutKey(e)) {
        case db.shortcuts.right:
          db.grade(true)
          break
        case db.shortcuts.wrong:
          db.grade(false)
          break
        case db.shortcuts.star:
          if (word) db.star(word)
          break
        case db.shortcuts.previous:
          db.markPreviousWrong()
          break
        case db.shortcuts.note:
          if (cursor) {
            view.follow(false)
            requestNote(true)
          }
          break
        default:
          return
      }
      e.preventDefault()
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [word, cursor, animated, view.current, view.extent])
  const phase = !q
    ? '本轮完成'
    : q.practice
      ? '错词回炉'
      : db.details(word).card
        ? '到期复习'
        : '学习新词'
  return (
    <>
      <div className="toolbar">
        <strong>
          {phase} · 剩余 {s.queue.length}
        </strong>
        <button
          disabled={!db.canMarkPreviousWrong}
          onClick={() => db.markPreviousWrong()}
          title="把上一个「记得」改为「忘了」"
        >
          <Undo2 />
          上一词改错 <kbd>{db.shortcuts.previous}</kbd>
        </button>
        {view.away && (
          <button className="return-current" onClick={() => view.follow()}>
            回到当前
          </button>
        )}
        <button className="right" onClick={openSettings}>
          <Keyboard />
          快捷键
        </button>
      </div>
      <Head />
      <div
        className="stage"
        ref={view.stage}
        onScroll={view.onScroll}
        onWheel={view.stop}
        onPointerDown={view.stop}
        aria-label="连续背诵词表"
      >
        <div className="study-track" style={{ height: view.extent }}>
          {q && (
            <div
              aria-hidden
              className="focus-band"
              style={{ transform: 'translateY(' + view.current + 'px)', height: rowHeight }}
            />
          )}
          {Array.from({ length: view.end - view.start }, (_, n) => {
            const pos = n + view.start
            const answer = s.past[pos]
            const item = answer ?? s.queue[pos - cursor]
            const w = book.words[item.index]
            const unit = view.headings.get(pos)
            return (
              <div
                className="study-item"
                key={pos + '-' + item.index}
                data-pos={pos}
                style={{ top: view.offsets[pos], height: view.offsets[pos + 1] - view.offsets[pos] }}
              >
                {unit && (
                  <div className="chapter-label">
                    <BookOpen />第 {chapterNumbers.get(unit)} 章 <span>{unit}</span>
                  </div>
                )}
                <Row
                  w={w}
                  i={item.index}
                  mode={answer ? 'answer' : pos === cursor ? 'active' : 'hidden'}
                  revision={rowState(w)}
                  ok={answer?.ok}
                  answerIndex={answer && !answer.locked && pos >= cursor - 6 ? pos : undefined}
                  show={show}
                />
              </div>
            )
          })}
          {!q && (
            <div className="finish" style={{ top: view.current }}>
              本轮已完成
              <button className="primary" onClick={() => changeMode(false, animated)}>
                返回词表
              </button>
            </div>
          )}
        </div>
      </div>
      <footer className="key-hints">
        {actions.map((action) => (
          <span key={action}>
            <kbd>{db.shortcuts[action]}</kbd>
            {keyLabels[action]}
          </span>
        ))}
      </footer>
    </>
  )
}
function Head() {
  return (
    <div className="row labels">
      <span>序号</span>
      <span>单词与音标</span>
      <span>中文释义</span>
      <span>助记</span>
      <span>{db.session ? '自测' : '打卡历史'}</span>
      <span>操作</span>
    </div>
  )
}
function App() {
  const [dataBusy, setDataBusy] = useState(false)
  const [, refresh] = useReducer((n) => n + 1, 0)
  const [dialog, D] = useState<'import' | 'settings' | Word | null>(null),
    [chapter, C] = useState(''),
    [filter, F] = useState('全部'),
    [search, Q] = useState(''),
    [page, P] = useState(0),
    [browseFold, setBrowseFold] = useState(false),
    [studyFold, setStudyFold] = useState(true),
    [jump, setJump] = useState<{ unit: string } | null>(null)
  const studying = !!db.session
  const fold = studying ? studyFold : browseFold
  const [reduced, setReduced] = useState(() => matchMedia('(prefers-reduced-motion: reduce)').matches)
  useEffect(() => {
    const media = matchMedia('(prefers-reduced-motion: reduce)')
    const update = () => setReduced(media.matches)
    media.addEventListener('change', update)
    return () => media.removeEventListener('change', update)
  }, [])
  const animated = db.motion === 'on' || (db.motion === 'system' && !reduced)
  db.onChange = refresh
  const book = db.book,
    words = book?.words || []
  const units = useMemo(() => Array.from(new Set(words.map((w) => w.unit))), [book])
  const summary = useMemo(() => {
    if (db.session) return { fresh: db.session.fresh, due: db.session.queue.length - db.session.fresh }
    const plan = db.plan()
    return { fresh: plan.fresh.length, due: plan.due.length + plan.practice.length }
  }, [book, db.session, db.hour, db.version])
  const current = chapter || units[0]
  const all = search.trim() || filter !== '全部'
  const list = useMemo(
    () =>
      studying
        ? []
        : words
            .map((w, i) => ({ w, i }))
            .filter(({ w }) => {
              if (!all) return w.unit === current
              const d = db.details(w)
              if (
                (filter === '标星' && !d.star) ||
                (filter === '已斩' && !d.cut) ||
                (filter === '错词' && !d.history?.some((h) => !h.ok))
              )
                return false
              return [w.word, d.meaning, d.note]
                .join(' ')
                .toLowerCase()
                .includes(search.trim().toLowerCase())
            }),
    [book, filter, current, search, db.version, studying],
  )
  const pages = Math.max(1, Math.ceil(list.length / 80)),
    pn = Math.min(page, pages - 1)
  const area = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (area.current) area.current.scrollTop = 0
  }, [book, current, search, filter, pn])
  const show = useMemo(() => (w: Word) => D(w), [])
  function reset(unit = '') {
    C(unit)
    Q('')
    F('全部')
    P(0)
    D(null)
  }

  const chosen = typeof dialog === 'object' && dialog ? db.details(dialog) : null
  return (
    <div
      className={
        'app' +
        (db.dark ? ' dark' : '') +
        (fold ? ' fold' : '') +
        (animated ? ' motion' : '') +
        (studying ? ' studying' : '')
      }
    >
      <nav inert={fold}>
        <div className="brand">
          <BookMarked />
          <strong>单词簿</strong>
          <span>LexLedger</span>
        </div>
        {book && (
          <>
            <label className="shelf">
              <LibraryBig />
              我的词书 <ChevronDown />
              <select
                aria-label="切换词书"
                value={book.id}
                onChange={(e) => {
                  db.select(e.target.value)
                  reset()
                }}
              >
                {db.books.map((b, i) => (
                  <option value={b.id} key={b.id}>
                    {b.name} · {db.books.length - i}
                  </option>
                ))}
              </select>
            </label>
            <button className="add" onClick={() => D('import')}>
              <Plus />
              导入词书
            </button>
            <div className="unitHead">
              章节目录 <span>{units.length}</span>
            </div>
            <div className="units">
              {(!studying || !fold) &&
                units.map((u) => (
                  <button
                    key={u}
                    className={
                      (
                        studying
                          ? u === words[db.session?.queue[0]?.index ?? -1]?.unit
                          : !all && u === current
                      )
                        ? 'selected'
                        : ''
                    }
                    onClick={() => (studying ? setJump({ unit: u }) : reset(u))}
                  >
                    <BookOpen />
                    <span>{u}</span>
                  </button>
                ))}
            </div>
          </>
        )}
        {!book && (
          <div className="emptyShelf">
            <LibraryBig />
            我的词书 <span>0</span>
          </div>
        )}
        <div className="bottom">
          <button onClick={() => D('settings')}>
            <Settings2 />
            学习设置
          </button>
          <button title="切换主题" onClick={() => db.preferences(db.hour, !db.dark)}>
            {db.dark ? <Sun /> : <Moon />}
          </button>
        </div>
      </nav>
      <main>
        <header className="top">
          <button
            aria-expanded={!fold}
            title="收起或展开目录"
            onClick={() => (studying ? setStudyFold(!fold) : setBrowseFold(!fold))}
          >
            <PanelLeft />
          </button>
          <h1>{book ? book.name : '单词簿'}</h1>
          {book && (
            <>
              <span>{words.length} 词</span>
              <div className="right">
                {summary.due} 待复习　{summary.fresh} 未学
              </div>
              {db.session ? (
                <button
                  className="primary mode-switch"
                  key="exit"
                  onClick={() => changeMode(false, animated)}
                >
                  <LogOut /> 退出背诵 <kbd>Esc</kbd>
                </button>
              ) : (
                <button
                  className="primary mode-switch"
                  key="start"
                  onClick={() => {
                    setJump(null)
                    setStudyFold(true)
                    changeMode(true, animated)
                  }}
                >
                  开始背诵 <ArrowRight />
                </button>
              )}
            </>
          )}
          {!book && <span className="right">离线使用 · 数据保存在本机</span>}
        </header>
        {db.error && (
          <div className="error" role="alert">
            保存失败，请先导出备份。{db.error}
            <button onClick={() => db.flush()}>重试</button>
          </div>
        )}
        {!book ? (
          <div className="welcome">
            <div className="intro">
              <div className="illustration">
                <BookMarked size={58} />
                <Feather size={35} />
              </div>
              <h2>导入第一本词书</h2>
              <p>按原书顺序浏览，在词表里写助记，遮住中文逐行自测。</p>
            </div>
            <Importer done={() => reset()} />
          </div>
        ) : db.session ? (
          <Study
            show={show}
            openSettings={() => D('settings')}
            animated={animated}
            units={units}
            jump={jump}
          />
        ) : (
          <>
            <div className="toolbar">
              <strong>{all ? '全书' : current}</strong>
              <span>{list.length} 词</span>
              <div className="tabs">
                {['全部', '标星', '错词', '已斩'].map((t) => (
                  <button
                    key={t}
                    className={filter === t ? 'selected' : ''}
                    onClick={() => {
                      F(t)
                      P(0)
                    }}
                  >
                    {t}
                  </button>
                ))}
              </div>
              <label className="search">
                <Search />
                <input
                  aria-label="搜索本书单词、释义或助记"
                  type="search"
                  placeholder="搜索本书单词、释义或助记"
                  value={search}
                  onChange={(e) => {
                    Q(e.target.value)
                    P(0)
                  }}
                />
              </label>
            </div>
            <Head />
            <div className="scroll" ref={area} key={JSON.stringify([book.id, current, filter, pn])}>
              {list.slice(pn * 80, pn * 80 + 80).map(({ w, i }) => (
                <Row key={book.id + i} w={w} i={i} revision={rowState(w)} show={show} />
              ))}
              {!list.length && (
                <div className="finish">
                  没有匹配的单词 <button onClick={() => reset()}>返回章节</button>
                </div>
              )}
            </div>
            <footer>
              <span>点击释义或助记直接编辑 · 全局共享</span>
              <span className="right">
                {db.error ? '未保存' : db.saving ? '正在保存…' : '本机自动保存'}
              </span>
              <button aria-label="上一页" disabled={!pn} onClick={() => P(pn - 1)}>
                <ChevronLeft />
              </button>
              {pn + 1} / {pages}
              <button aria-label="下一页" disabled={pn + 1 >= pages} onClick={() => P(pn + 1)}>
                <ChevronRight />
              </button>
            </footer>
          </>
        )}
      </main>
      {dialog === 'import' && (
        <Modal title="导入为新词书" close={() => D(null)}>
          <Importer done={() => reset()} />
        </Modal>
      )}
      {dialog === 'settings' && (
        <Modal
          title="学习设置"
          close={() => {
            if (!dataBusy) D(null)
          }}
        >
          {desktop && <DataDirectorySettings onBusy={setDataBusy} />}
          <KeySettings />
          <label className="motion-choice">
            界面动效
            <select
              aria-label="界面动效"
              value={db.motion}
              onChange={(e) => db.setMotion(e.target.value as typeof db.motion)}
            >
              <option value="on">开启</option>
              <option value="system">跟随系统</option>
              <option value="off">关闭</option>
            </select>
          </label>
          <label className="accent-selector">
            音标偏好
            <select
              aria-label="音标偏好"
              value={db.accent}
              onChange={(e) => db.setAccent(e.target.value === 'uk' ? 'uk' : 'us')}
            >
              <option value="us">美式英语 · US</option>
              <option value="uk">英式英语 · UK</option>
            </select>
          </label>
          <p>
            词表和背诵共用此设置。「估」为规则推算，「原」为词书自带的未分类音标。点打卡历史可对照两种音标。
          </p>
          <label>
            每日换日时间　
            <select value={db.hour} onChange={(e) => db.preferences(+e.target.value, db.dark)}>
              {Array.from({ length: 24 }, (_, i) => (
                <option key={i} value={i}>
                  {i}:00
                </option>
              ))}
            </select>
          </label>
          <p>
            先复习到期词，再按书中顺序学习新词。按「斩」后，所有词书都会跳过这个词。复活会重置各书的记忆曲线，保留历史。
          </p>
          <p>清空手动释义可恢复原义。星标按书保存。</p>
          <p>
            {desktop ? '桌面版 · 本机 SQLite' : '浏览器版 · 本浏览器的 IndexedDB'}，与其他版本不互通。
          </p>
          <button
            className="add"
            onClick={() => {
              const a = document.createElement('a')
              a.href = URL.createObjectURL(new Blob([db.exportData()], { type: 'application/json' }))
              a.download = 'LexLedger-data.json'
              a.click()
              setTimeout(() => URL.revokeObjectURL(a.href), 2000)
            }}
          >
            导出全部数据副本
          </button>
          <details className="licenses">
            <summary>离线词库与使用许可</summary>
            <pre>{licenses.notice}</pre>
            {[
              ['CMUdict', licenses.cmu],
              ['MFA · CC BY 4.0', licenses.mfa],
              ['维基词典 · CC BY-SA 4.0', licenses.wiki],
            ].map(([title, body]) => (
              <details key={title}>
                <summary>{title}</summary>
                <pre>{body}</pre>
              </details>
            ))}
          </details>
        </Modal>
      )}
      {chosen && dialog && typeof dialog === 'object' && (
        <Modal title={dialog.word + ' · 打卡历史'} close={() => D(null)}>
          <div className="readings">
            {(
              [
                ['美式', chosen.us],
                ['英式', chosen.uk],
              ] as const
            ).map(([label, value]) => (
              <div key={label}>
                <b>{label}</b>　{value?.ipa || '未收录'}　
                {value && <small>{sources[value.source]}</small>}
              </div>
            ))}
            {dialog.phonetic && (
              <div>
                <b>原书</b>　{dialog.phonetic}
              </div>
            )}
            {chosen.wikiTitle && (
              <small>
                中文维基词典贡献者 · CC BY-SA 4.0 · 原文及署名历史
                <br />
                https://zh.wiktionary.org/wiki/
                {encodeURIComponent(chosen.wikiTitle.replaceAll(' ', '_'))}
              </small>
            )}
          </div>
          <p>
            原释义　{chosen.original || '暂无'}　
            {chosen.cut ? '已斩' : chosen.card ? '下次复习 ' + date(chosen.card.due) : '新词'}
          </p>
          {!chosen.history?.length && <p>还没有本书的打卡记录。</p>}
          {chosen.history
            ?.slice()
            .reverse()
            .map((l, i) => (
              <p key={i}>
                {when(l.at)}　{l.practice ? '回炉' : '主线'}　{l.ok ? '记得' : '忘了'}
              </p>
            ))}
          {dialog.anki?.map((time, i) => (
            <p key={i}>Anki　{when(time)}</p>
          ))}
        </Modal>
      )}
    </div>
  )
}
initialize()
  .then(() => root.render(<App />))
  .catch((e) => {
    document.body.textContent = '本地数据读取失败：' + String(e)
  })
