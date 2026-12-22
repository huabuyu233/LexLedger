import test from 'node:test'
import assert from 'node:assert/strict'
import { Ledger, normalize } from '../src/core/ledger.ts'

function memory() {
  const records = new Map()
  let version = 0
  return {
    async read() {
      return [version, [...records]]
    },
    async commit(rev, batch) {
      assert.equal(rev, version, 'stale client')
      for (const [k, v] of batch) records.set(k, v)
      return ++version
    },
  }
}
const words = ['bank', 'carry on', 'unlisted', 'XYZ', 'end'].map((word) => ({ word }))
const today = new Date(2026, 9, 15, 12)
const at = Number(today)
test('上一词改错仅影响刚答对的词，重复触发不反转、不重复回炉', async () => {
  const a = new Ledger(memory(), '')
  await a.add('A', words)
  a.start(today)
  await a.markPreviousWrong()
  assert.equal(a.session.queue.length, words.length)
  await a.grade(true, at)
  await a.grade(true, at + 1)
  assert.equal(a.canMarkPreviousWrong, true)
  await a.markPreviousWrong()
  assert.equal(a.canMarkPreviousWrong, false)
  await a.markPreviousWrong()
  assert.deepEqual(
    a.session.past.map((x) => x.ok),
    [true, false],
  )
  assert.deepEqual(
    a.session.queue.map((x) => x.index),
    [2, 3, 4, 1],
  )
  await a.grade(false, at + 2)
  await a.markPreviousWrong()
  assert.equal(a.details(a.book.words[2]).history[0].ok, false)
})

test('快捷键随偏好保存，缺失、重复或非法配置回退到默认键位', async () => {
  const store = memory()
  const a = new Ledger(store, '')
  const defaults = { wrong: 'Q', previous: 'W', right: 'E', star: 'S', note: 'N' }
  assert.deepEqual(a.shortcuts, defaults)
  const keys = { wrong: '1', previous: '2', right: '3', star: 'F', note: 'G' }
  await a.setShortcuts(keys)
  const b = new Ledger(store, '')
  await b.load()
  assert.deepEqual(b.shortcuts, keys)
  assert.deepEqual(JSON.parse(b.exportData()).shortcuts, keys)
  for (const bad of [undefined, { ...keys, wrong: '3' }, { ...keys, note: 'Esc' }]) {
    await b.setShortcuts(bad)
    assert.deepEqual(b.shortcuts, defaults)
  }
})

test('跨章节去重保留首位，合并不同释义并补齐音标', () => {
  const rows = normalize([
    { word: ' take   off ', unit: 'A', meaning: '起飞' },
    { word: ' ' },
    { word: 'Z' },
    { word: 'take off', unit: 'B', meaning: '脱下', phonetic: 'IPA' },
    { word: 'take off', meaning: '起飞' },
  ])
  assert.deepEqual(
    rows.map((w) => w.word),
    ['take off', 'Z'],
  )
  assert.equal(rows[0].unit, 'A')
  assert.equal(rows[0].meaning, '起飞、脱下')
  assert.equal(rows[0].phonetic, 'IPA')
  assert.equal(normalize(Array.from({ length: 81 }, (_, i) => ({ word: 'w' + i })))[80].unit, 'List 2')
})
test('同名导入独立，手动释义和助记跨书，复活重置排期并保留历史与标星', async () => {
  const store = memory()
  const a = new Ledger(store, 'bank|IPA|银行')
  await a.add('A', words)
  const first = a.book.id,
    w = a.book.words[0]
  assert.equal(a.details(w).meaning, '银行')
  await a.star(w)
  await a.edit(w, 'definition', '堤岸')
  await a.edit(w, 'note', '笔记')
  a.start(today)
  await a.grade(false, at)
  await a.toggleCut(w)
  await a.add('A', [{ word: 'bank', meaning: '银行业' }])
  const w2 = a.book.words[0]
  assert.notEqual(a.active, first)
  assert.equal(a.details(w2).meaning, '堤岸')
  assert.equal(a.details(w2).note, '笔记')
  assert.equal(a.details(w2).star, undefined)
  assert.equal(a.details(w2).history, undefined)
  assert.equal(a.plan(today).fresh.length, 0)
  await a.toggleCut(w2)
  await a.edit(w2, 'definition', '')
  assert.equal(a.details(w2).meaning, '银行业')
  await a.select(first)
  const b = new Ledger(store, '')
  await b.load()
  assert.equal(b.books.length, 2)
  assert.equal(b.book.id, first)
  assert.equal(b.details(w).star, true)
  assert.equal(b.details(w).history.length, 1)
  assert.equal(b.details(w).card, undefined)
  assert.equal(b.plan(today).fresh.length, 5)
})
test('改判重算 FSRS，回炉一次且不重复推进排期', async () => {
  const a = new Ledger(memory(), '')
  await a.add('A', words)
  a.start(today)
  const w = a.book.words[0]
  await a.grade(false, at)
  const first = JSON.stringify(a.details(w).card)
  assert.deepEqual(
    a.session.queue.map((q) => q.index),
    [1, 2, 3, 0, 4],
  )
  await a.star(w)
  await a.correct()
  assert.equal(a.details(w).star, true)
  assert.equal(a.details(w).history.length, 1)
  assert.equal(a.session.queue.length, 4)
  assert.notEqual(JSON.stringify(a.details(w).card), first)
  await a.correct()
  assert.equal(JSON.stringify(a.details(w).card), first)
  for (let i = 1; i <= 3; i++) await a.grade(true, at + i)
  assert.equal(a.session.queue[0].practice, true)
  await a.grade(false, at + 5)
  assert.equal(a.session.queue.length, 1)
  assert.equal(JSON.stringify(a.details(w).card), first)
  assert.equal(a.details(w).history.length, 2)
})
test('跨日和重启，未作答不计入进度，到期词先于新词，读取已序列化的 FSRS 卡片', async () => {
  const store = memory(),
    a = new Ledger(store, '')
  await a.add('A', words)
  a.start(today)
  await a.grade(true, at)
  a.end()
  const b = new Ledger(store, '')
  await b.load()
  const w = b.book.words[0]
  const due = new Date(b.details(w).card.due)
  due.setHours(4, 0, 0, 0)
  assert.equal(b.plan(new Date(+due - 1)).due.length, 0)
  assert.equal(b.plan(due).due.length, 1)
  assert.equal(b.plan(due).fresh.length, 4)
  b.start(due)
  assert.equal(b.session.queue[0].index, 0)
  await b.grade(true, +due)
  assert.equal(b.details(w).card.reps, 2)
  assert.equal(b.plan(due).due.length, 0)
})
test('保存失败可见且可重试', async () => {
  const store = memory()
  const good = store.commit
  store.commit = async () => {
    throw Error('unavailable')
  }
  const a = new Ledger(store, '')
  await a.add('B', words)
  assert.match(a.error, /unavailable/)
  store.commit = good
  await a.flush()
  assert.equal(a.error, '')
  const b = new Ledger(store, '')
  await b.load()
  assert.equal(b.book.name, 'B')
})
test('改判多行之前的结果，不丢后续打卡、不重复插入已完成的回炉', async () => {
  const a = new Ledger(memory(), '')
  await a.add('B', words)
  a.start(today)
  await a.grade(true, at)
  await a.grade(true, at + 1)
  await a.grade(true, at + 2)
  await a.correct(0)
  assert.deepEqual(
    a.session.queue.map((q) => q.index),
    [3, 0, 4],
  )
  await a.correct(0)
  assert.deepEqual(
    a.session.queue.map((q) => q.index),
    [3, 4],
  )
  assert.equal(a.details(a.book.words[1]).history.length, 1)
  await a.correct(0)
  await a.grade(true, at + 3)
  await a.grade(false, at + 4)
  await a.correct(0)
  await a.correct(0)
  assert.deepEqual(
    a.session.queue.map((q) => q.index),
    [4],
  )
  assert.equal(a.details(a.book.words[0]).history.length, 2)
  assert.equal(a.details(a.book.words[0]).retry, undefined)
})
