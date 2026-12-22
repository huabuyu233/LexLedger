import { gunzipSync, strFromU8 } from 'fflate'

export type Accent = 'us' | 'uk'
export const sources = {
  cmu: 'CMUdict 转写',
  mfa: 'MFA 英式转写，重音按音节匹配',
  alias: 'CMUdict 拼写变体',
  edit: '本地编写（含 AI 辅助）',
  wiki: '中文维基词典',
  rule: '规则推算，未经词典核实',
  book: '词书提供',
  local: '基础词库',
}
type Source = keyof typeof sources
export type Reading = { ipa: string; source: Source }
export type Lookup = {
  us?: Reading
  uk?: Reading
  meaning?: string
  wikiTitle?: string
  neutral?: Reading
}

// Keep decompressed rows as a single string. Avoid allocating per-entry objects
// for hundreds of thousands of headwords the user may never look up.
class Index {
  private data = ''
  private lines = new Map<string, number>()
  constructor(bytes?: Uint8Array) {
    if (!bytes) return
    this.data = strFromU8(gunzipSync(bytes))
    let begin = this.data.indexOf('\n') + 1
    while (begin < this.data.length) {
      const end = this.data.indexOf('\n', begin)
      const tab = this.data.indexOf('\t', begin)
      if (tab < begin || end <= tab) throw Error('内置词库行格式有误')
      this.lines.set(this.data.slice(begin, tab), begin)
      begin = end + 1
    }
  }
  get(key: string) {
    const offset = this.lines.get(key) ?? this.lines.get(key.toLowerCase())
    if (offset === undefined) return []
    return this.data.slice(offset, this.data.indexOf('\n', offset)).split('\t')
  }
}

function reading(value: string | undefined, source: Source): Reading | undefined {
  return value
    ? {
        ipa: value
          .split('|')
          .map((v) => '/' + v + '/')
          .join('、'),
        source,
      }
    : undefined
}

export class Lexicon {
  private base = new Map<string, string[]>()
  private phones: Index
  private supplement: Index
  constructor(starter = '', phones?: Uint8Array, supplement?: Uint8Array) {
    for (const line of starter.trim().split(/\r?\n/)) {
      const [key, ...fields] = line.split('|')
      if (key) this.base.set(key, fields)
    }
    this.phones = new Index(phones)
    this.supplement = new Index(supplement)
  }
  lookup(word: string): Lookup {
    // An imported headword can include a parenthetical spelling note.
    // Only strip it for lookup. Keep the original word and progress key intact.
    const key = word.normalize('NFC').trim().replace(/[’‘]/g, "'")
      .replace(/\s*[（(](?:美|英)(?:式)?\s+[A-Za-z-]+[)）]$/, '')
    const [neutral, meaning] = this.base.get(key) ?? this.base.get(key.toLowerCase()) ?? []
    const [, am, br, amSource, brSource] = this.phones.get(key)
    const [title, wAm, wBr, zh] = this.supplement.get(key)
    const pick = (ipa: string, source: string, wiki: string) => {
      if (source === 'edit') return reading(ipa, 'edit')
      return reading(wiki, 'wiki') ?? reading(ipa, source as Source)
    }
    return {
      us: pick(am, amSource, wAm),
      uk: pick(br, brSource, wBr),
      wikiTitle: title,
      meaning: meaning || zh,
      neutral: neutral ? { ipa: neutral, source: 'local' } : undefined,
    }
  }
}
