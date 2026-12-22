import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { Lexicon } from '../src/core/lexicon.ts'
import { Ledger } from '../src/core/ledger.ts'

const asset = (name) => readFileSync(new URL('../lexicons/' + name, import.meta.url))
const dict = new Lexicon('', asset('phonetics.tsv.gz'), asset('wiktionary.tsv.gz'))

function memory(initial = []) {
  const records = new Map(initial)
  let revision = 0
  return {
    async read() { return [revision, [...records]] },
    async commit(expected, batch) {
      assert.equal(expected, revision)
      for (const [key, value] of batch) records.set(key, value)
      return ++revision
    },
  }
}

test('真实词典提供分口音转写、多音词与中文释义', () => {
  const water = dict.lookup('water')
  assert.equal(water.us.ipa, '/ˈwɔtɚ/')
  assert.equal(water.uk.ipa, '/ˈwɔːtə/')
  assert.match(water.meaning, /水/)
  const read = dict.lookup('read')
  assert.equal(read.us.ipa, '/riːd/、/red/')
  assert.equal(read.uk.ipa, '/riːd/、/red/')
})

test('切换口音即时生效，保留复习记录并跨加载保存', async () => {
  const store = memory()
  const ledger = new Ledger(store, dict)
  await ledger.add('测试', [{ word: 'water', phonetic: '/custom/' }])
  const word = ledger.book.words[0]
  assert.equal(ledger.accent, 'us')
  assert.equal(ledger.details(word).phonetic, '/ˈwɔtɚ/')
  assert.equal(ledger.details(word).label, '美')
  ledger.start()
  await ledger.grade(true, Date.now())
  const before = JSON.stringify([ledger.details(word).card, ledger.details(word).history, ledger.session])
  await ledger.setAccent('uk')
  assert.equal(ledger.details(word).phonetic, '/ˈwɔːtə/')
  assert.equal(ledger.details(word).label, '英')
  assert.equal(JSON.stringify([ledger.details(word).card, ledger.details(word).history, ledger.session]), before)
  const restored = new Ledger(store, dict)
  await restored.load()
  assert.equal(restored.accent, 'uk')
  assert.equal(restored.details(restored.book.words[0]).phonetic, '/ˈwɔːtə/')
  assert.deepEqual(restored.details(restored.book.words[0]).history, ledger.details(word).history)
})

test('旧偏好默认美音，明确口音优先，缺失时仅回退通用音标', async () => {
  const store = memory([['prefs', JSON.stringify({ active: '', dark: true, hour: 4, order: [] })]])
  const ledger = new Ledger(store, dict)
  await ledger.load()
  assert.equal(ledger.accent, 'us')
  assert.equal(ledger.dark, true)
  await ledger.add('测试', [
    { word: 'water', us: '/book-us/', uk: '/book-uk/', phonetic: '/neutral/' },
    { word: 'unlistedxyz', phonetic: '/neutral/', us: '/only-us/' },
    { word: 'unknownxyz', us: '/only-us/' },
  ])
  const [water, neutral, unknown] = ledger.book.words
  assert.equal(ledger.details(water).phonetic, '/book-us/')
  await ledger.setAccent('uk')
  assert.equal(ledger.details(water).phonetic, '/book-uk/')
  assert.equal(ledger.details(neutral).phonetic, '/neutral/')
  assert.equal(ledger.details(neutral).label, '原')
  assert.equal(ledger.details(unknown).phonetic, '')
  assert.equal(ledger.details(unknown).label, '')
  await ledger.edit(water, 'definition', '饮用水')
  assert.equal(ledger.details(water).meaning, '饮用水')
  await ledger.edit(water, 'definition', '')
  assert.match(ledger.details(water).meaning, /水/)
})
