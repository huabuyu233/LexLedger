import Papa from 'papaparse'
import readXlsx from 'read-excel-file'
import { unzipSync } from 'fflate'
import { Decompress } from 'fzstd'
import initSQL from 'sql.js/dist/sql-wasm-inline.js'
import type { Entry } from './core/ledger.ts'

const aliases = {
  word: [
    'word',
    'term',
    'expression',
    'front',
    'headword',
    '单词',
    '英文',
    '词目',
    '词汇',
    '英语',
    '正面',
    '短语',
  ],
  meaning: [
    'meaning',
    'definition',
    'translation',
    'back',
    '释义',
    '中文',
    '中文释义',
    '解释',
    '背面',
    '翻译',
  ],
  us: ['us', 'us_ipa', 'ipa_us', 'usipa', 'phonetic_us', '美式音标', '美音', '美标'],
  uk: ['uk', 'uk_ipa', 'ipa_uk', 'ukipa', 'phonetic_uk', '英式音标', '英音', '英标'],
  phonetic: ['phonetic', 'ipa', '音标', 'phonetics', 'pronunciation'],
  note: ['mnemonic', 'note', 'memo', 'notes', '助记', '备注', '助记备注', '笔记'],
  unit: ['unit', 'chapter', 'list', 'lesson', '章节', '单元', '分组'],
}
const fields = Object.keys(aliases) as (keyof typeof aliases)[]
const nameOf = (s: string) => fields.find((k) => aliases[k].includes(s.trim().toLowerCase()))
function objectRow(object: Record<string, unknown>): Entry {
  const item: Entry = { word: '' }
  for (const [name, value] of Object.entries(object)) {
    const k = nameOf(name)
    if (k && value != null && typeof value !== 'object') item[k] = String(value).trim()
  }
  return item
}
function grid(rows: string[][]) {
  if (!rows.length) return []
  const header =
    rows[0].some((v) => nameOf(v) === 'word') && (rows[0].length > 1 || rows[0][0] === '单词')
  const names = header
    ? rows[0]
    : rows[0].length >= 3 && /^\s*[/\[]/.test(rows[0][1])
      ? ['word', 'phonetic', 'meaning', 'note', 'unit']
      : ['word', 'meaning', 'phonetic', 'note', 'unit']
  return rows
    .slice(header ? 1 : 0)
    .map((row) => objectRow(Object.fromEntries(names.map((name, i) => [name, row[i]]))))
    .filter((r) => r.word)
}
export function parseText(source: string, ext = '') {
  const text = source.replace(/^\uFEFF/, '').trimEnd()
  if (ext === 'json' || (/^\s*[\[{]/.test(text) && !ext)) {
    const root = JSON.parse(text)
    const rows = Array.isArray(root) ? root : root.words || root.entries
    if (!Array.isArray(rows)) throw Error('JSON 需要词条数组或 words 数组。')
    return rows
      .map((r: unknown) =>
        typeof r === 'string' ? { word: r.trim() } : objectRow((r || {}) as Record<string, unknown>),
      )
      .filter((r: Entry) => r.word)
  }
  if (
    ext === 'csv' ||
    ext === 'tsv' ||
    text.includes('\t') ||
    (!ext && text.split(/\r?\n/).every((s) => s.includes(',')))
  ) {
    const p = Papa.parse<string[]>(text, {
      delimiter: ext === 'tsv' || text.includes('\t') ? '\t' : ',',
      skipEmptyLines: 'greedy',
    })
    if (p.errors.some((e) => e.type === 'Quotes')) throw Error('CSV 引号不匹配。')
    return grid(p.data)
  }
  let unit = ''
  const rows: Entry[] = []
  for (const s of text.split(/\r?\n/)) {
    const word = s.trim()
    if (word.startsWith('#')) unit = word.slice(1).trim()
    else if (word) rows.push({ word, unit })
  }
  return rows
}
function clean(html: string) {
  const doc = new DOMParser().parseFromString(
    '<template>' + html.replace(/<br\s*\/?\s*>/gi, '\n') + '</template>',
    'text/html',
  )
  const frag = doc.querySelector('template')!.content
  frag.querySelectorAll('script,style,svg,audio,video,img,iframe,object').forEach((el) => el.remove())
  return (frag.textContent || '').replace(/\[sound:[^\]]*\]/gi, '').trim()
}
async function anki(file: File) {
  let size = 0
  const files = unzipSync(new Uint8Array(await file.arrayBuffer()), {
    filter: (f) => {
      if (!/^collection\.anki(?:2|21|21b)$/.test(f.name)) return false
      size += f.originalSize
      if (size > 128 * 1024 * 1024) throw Error('牌组数据超过 128 MB。')
      return true
    },
  })
  let bytes = files['collection.anki21'] || files['collection.anki2']
  if (files['collection.anki21b']) {
    const parts: Uint8Array[] = []
    let length = 0
    const stream = new Decompress((chunk) => {
      length += chunk.length
      if (length > 128 * 1024 * 1024) throw Error('解压后的牌组过大。')
      parts.push(chunk.slice())
    })
    stream.push(files['collection.anki21b'], true)
    bytes = new Uint8Array(length)
    let offset = 0
    for (const p of parts) {
      bytes.set(p, offset)
      offset += p.length
    }
  }
  if (!bytes) throw Error('未找到 Anki 牌组。')
  const sql = await initSQL(),
    db = new sql.Database(bytes)
  try {
    db.run('PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;')
    const query = (s: string) => db.exec(s)[0]?.values || []
    const models = new Map<string, string[]>()
    if (query("SELECT name FROM sqlite_master WHERE type='table' AND name='fields'").length) {
      for (const [id, ord, n] of query('SELECT ntid,ord,name FROM fields NOT INDEXED')) {
        if (!models.has(String(id))) models.set(String(id), [])
        models.get(String(id))![Number(ord)] = String(n)
      }
    } else {
      const raw = JSON.parse(String(query('SELECT models FROM col')[0]?.[0] || '{}'))
      for (const id in raw)
        models.set(
          id,
          raw[id].flds.map((f: { name: string }) => f.name),
        )
    }
    const history = new Map<string, number[]>()
    if (query("SELECT name FROM sqlite_master WHERE type='table' AND name='revlog'").length) {
      for (const [nid, time] of query(
        'SELECT cards.nid,revlog.id FROM revlog JOIN cards ON cards.id=revlog.cid ORDER BY revlog.id',
      )) {
        if (!history.has(String(nid))) history.set(String(nid), [])
        history.get(String(nid))!.push(Number(time))
      }
    }
    const rows: Entry[] = []
    let skipped = 0
    for (const [nid, mid, raw] of query('SELECT id,mid,flds FROM notes ORDER BY id')) {
      const parts = String(raw).split('\x1f').map(clean)
      const names = models.get(String(mid)) || []
      const row = objectRow(Object.fromEntries(names.map((n, i) => [n, parts[i]])))
      if (!names.some((n) => nameOf(n) === 'word')) row.word = parts[0]
      if (
        !names.some((n) => nameOf(n) === 'meaning') &&
        names.findIndex((n) => nameOf(n) === 'word') <= 0
      )
        row.meaning = parts[1]
      if (!row.word || row.word.includes('{{c')) {
        skipped++
        continue
      }
      rows.push({ ...row, anki: history.get(String(nid)) })
    }
    return { rows, skipped }
  } finally {
    db.close()
  }
}
export async function parseFile(file: File) {
  const ext = file.name.split('.').pop()?.toLowerCase() || ''
  if (file.size > 256 * 1024 * 1024) throw Error('请使用小于 256 MB 的文件。')
  if (ext === 'apkg') return anki(file)
  if (ext === 'xlsx') {
    const rows = await readXlsx(file)
    return { rows: grid(rows.map((row) => row.map((v) => String(v ?? '')))), skipped: 0 }
  }
  if (!['txt', 'csv', 'tsv', 'json'].includes(ext))
    throw Error('支持 TXT、CSV、TSV、JSON、XLSX 或 APKG。')
  return { rows: parseText(await file.text(), ext), skipped: 0 }
}
