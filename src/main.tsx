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
  Check,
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
    <dialog aria-label={title} ref={ref} onCancel={close}>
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
            <button title="忘了 F" onClick={() => db.grade(false)}>
              <X />
              忘了
            </button>
            <button title="记得 J" onClick={() => db.grade(true)}>
              <Check />
              记得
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
  return JSON.stringify([db.accent, d.history?.length, d.star, d.cut, d.meaning, d.note, d.card?.due])
}
function Study({ show }: { show: SelectWord }) {
  const s = db.session!,
    book = db.book!,
    q = s.queue[0]
  const word = q && book.words[q.index]
  const past = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const panel = past.current!,
      stage = panel.parentElement!
    function align() {
      const limit = Math.floor(stage.clientHeight * 0.48)
      let height = 0
      for (const row of Array.from(panel.children).reverse()) {
        if (height + row.clientHeight + 1 > limit && height) break
        height += row.getBoundingClientRect().height
      }
      panel.style.maxHeight = Math.min(limit, Math.ceil(height)) + 'px'
      panel.scrollTop = panel.scrollHeight
    }
    const observer = new ResizeObserver(align)
    observer.observe(stage)
    for (const child of panel.children) observer.observe(child)
    align()
    return () => observer.disconnect()
  }, [s.past])
  useEffect(() => {
    function keys(e: KeyboardEvent) {
      if (
        e.isComposing ||
        e.ctrlKey ||
        e.altKey ||
        e.metaKey ||
        e.repeat ||
        document.querySelector('dialog[open]') ||
        (e.target as HTMLElement).matches('input,textarea,select')
      )
        return
      switch (e.code) {
        case 'KeyJ':
          db.grade(true)
          break
        case 'KeyF':
          db.grade(false)
          break
        case 'KeyS':
          if (word) db.star(word)
          break
        case 'KeyZ':
          db.correct()
          break
        case 'KeyE':
          document
            .querySelector<HTMLTextAreaElement>('.past .answer:last-child [data-field=note]')
            ?.focus()
          break
        case 'Escape':
          db.end()
          break
        default:
          return
      }
      e.preventDefault()
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [word])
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
        <button disabled={!db.canCorrect} onClick={() => db.correct()}>
          <Undo2 />
          改判上一词 Z
        </button>
        <button onClick={() => db.end()}>结束背诵</button>
      </div>
      <Head />
      <div className="stage">
        <div className="past" ref={past}>
          {s.past.map((a, n) => (
            <Row
              w={book.words[a.index]}
              key={a.index + '-' + a.logIndex}
              answerIndex={a.locked ? undefined : n}
              i={a.index}
              mode="answer"
              revision={rowState(book.words[a.index])}
              ok={a.ok}
              show={show}
            />
          ))}
        </div>
        {q ? (
          s.queue
            .slice(0, 9)
            .map((item, n) => (
              <Row
                w={book.words[item.index]}
                i={item.index}
                key={item.index + '-' + n}
                mode={n ? 'hidden' : 'active'}
                revision={rowState(book.words[item.index])}
                show={show}
              />
            ))
        ) : (
          <div className="finish">
            本轮已完成{' '}
            <button className="primary" onClick={() => db.end()}>
              返回词表
            </button>
          </div>
        )}
      </div>
      <footer>F　忘了　　 J　记得　　 S　标星　　 E　补记上一词　　 Esc　结束</footer>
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
  const [, refresh] = useReducer((n) => n + 1, 0)
  const [dialog, D] = useState<'import' | 'settings' | Word | null>(null),
    [chapter, C] = useState(''),
    [filter, F] = useState('全部'),
    [search, Q] = useState(''),
    [page, P] = useState(0),
    [fold, A] = useState(false)
  db.onChange = refresh
  const book = db.book,
    words = book?.words || []
  const units = useMemo(() => Array.from(new Set(words.map((w) => w.unit))), [book])
  const summary = useMemo(() => {
    const plan = db.plan()
    return { fresh: plan.fresh.length, due: plan.due.length + plan.practice.length }
  }, [book, db.session, db.hour, db.version])
  const current = chapter || units[0]
  const all = search.trim() || filter !== '全部'
  const list = useMemo(
    () =>
      words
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
    [book, filter, current, search, db.version],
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
    <div className={'app' + (db.dark ? ' dark' : '') + (fold ? ' fold' : '')}>
      <nav>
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
              {units.map((u) => (
                <button
                  key={u}
                  disabled={!!db.session}
                  className={!all && u === current ? 'selected' : ''}
                  onClick={() => reset(u)}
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
          <button aria-expanded={!fold} title="收起或展开目录" onClick={() => A(!fold)}>
            <PanelLeft />
          </button>
          <h1>{book ? book.name : '单词簿'}</h1>
          {book && (
            <>
              <span>{words.length} 词</span>
              <div className="right">
                {summary.due} 待复习　{summary.fresh} 未学
              </div>
              {!db.session && (
                <button className="primary" onClick={() => db.start()}>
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
          <Study show={show} />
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
            <div className="scroll" ref={area}>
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
        <Modal title="学习设置" close={() => D(null)}>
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
