import { Lexicon } from './core/lexicon'
import vocab from './lexicon.txt?raw'
import phonetics from '../lexicons/phonetics.tsv.gz?inline'
import supplement from '../lexicons/wiktionary.tsv.gz?inline'
import notice from '../lexicons/NOTICE.txt?raw'
import cmu from '../lexicons/LICENSE-CMUdict.txt?raw'
import mfa from '../lexicons/LICENSE-MFA.txt?raw'
import wiki from '../lexicons/LICENSE-Wiktionary.txt?raw'

function bytes(url: string) {
  const raw = atob(url.slice(url.indexOf(',') + 1))
  const arr = new Uint8Array(raw.length)
  for (let i = 0; i < raw.length; i++) arr[i] = raw.charCodeAt(i)
  return arr
}
export function previewLexicon() {
  return new Lexicon(vocab, bytes(phonetics), bytes(supplement))
}
export const licenses = { notice, cmu, mfa, wiki }
