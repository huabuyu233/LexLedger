import { chromium } from 'playwright-core'
import { mkdirSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import assert from 'node:assert/strict'

mkdirSync('.local/tmp', { recursive: true })
const browser = await chromium.launch({ channel: 'msedge', headless: true })
const page = await browser.newPage({ viewport: { width: 1200, height: 820 }, reducedMotion: 'reduce' })
page.setDefaultTimeout(4500)
const errors = []
page.on('pageerror', (e) => errors.push(e.message))
const key = (k) => page.keyboard.press(k)
const stage = page.locator('.stage')
const read = () =>
  stage.evaluate((el) => {
    const active = el.querySelector('.active')
    return {
      scroll: el.scrollTop,
      count: el.querySelectorAll('.row').length,
      position:
        active &&
        active.getBoundingClientRect().top - el.getBoundingClientRect().top + active.clientHeight / 2,
      height: el.clientHeight,
      word: active?.dataset.word,
    }
  })
const settle = () => page.waitForTimeout(290)
async function switchView(direction) {
  await page.waitForFunction(
    (direction) =>
      document.documentElement.dataset.switching === direction &&
      document.getAnimations().some((a) => a.animationName === 'page-in' && a.playState === 'running'),
    direction,
  )
  const animations = await page.evaluate(() =>
    document
      .getAnimations()
      .filter((a) => a.animationName?.startsWith('page-'))
      .map((a) => a.animationName),
  )
  assert.ok(animations.includes('page-out') && animations.includes('page-in'))
  await page.waitForFunction(() => !document.documentElement.dataset.switching)
  console.log('PASS', direction, animations)
}
try {
  await page.goto(pathToFileURL('dist/index.html').href)
  const list = ['单词\t释义\t章节']
  for (let i = 0; i < 10000; i++)
    list.push('word' + i + '\t词条 ' + i + '\tUnit ' + (Math.floor(i / 10) + 1))
  await page
    .locator('input[type=file]')
    .setInputFiles({ name: 'study.tsv', mimeType: 'text/plain', buffer: Buffer.from(list.join('\n')) })
  await page.locator('.preview').waitFor()
  console.log('preview', await page.locator('.preview strong').textContent())
  await page.getByText('新建词书').click()
  await page.getByText('开始背诵').click()
  await switchView('study')
  assert.ok(await page.locator('nav[inert]').count())
  assert.match(await page.locator('.chapter-label').first().textContent(), /第 1 章/)
  assert.equal((await read()).scroll, 0)
  for (let i = 0; i < 7; i++) await key('e')
  await settle()
  const before = await read()
  assert.ok(Math.abs(before.position - before.height * 0.6) < 2)
  assert.ok(before.count < 22)
  await key('q')
  await settle()
  const after = await read()
  assert.equal(after.scroll - before.scroll, 76)
  assert.equal(after.position, before.position)
  await key('e')
  await settle()
  const preChapter = await read()
  await key('e')
  await settle()
  const chapter = await read()
  assert.equal(chapter.scroll - preChapter.scroll, 112)
  assert.equal(chapter.word, 'word10')
  assert.match(await page.locator('.chapter-label').first().textContent(), /第 2 章/)
  await page.screenshot({ path: '.local/tmp/chapter.png' })
  console.log('PASS 10k rows, anchor, step, chapter', before, after, chapter)
  await key('e')
  await settle()
  assert.equal((await read()).word, 'word7')
  await key('e')
  await settle()
  assert.equal((await read()).word, 'word11')
  const fold = page.getByTitle('收起或展开目录')
  await fold.click()
  await settle()
  await page.getByText('Unit 501', { exact: true }).first().click()
  await page.locator('[data-word="word5000"]').waitFor()
  assert.ok((await read()).count < 22)
  await page.getByText('回到当前').click()
  await page.locator('.active').waitFor()
  await stage.evaluate((el) => {
    el.scrollTop = 0
  })
  await page.locator('[data-word="word0"]').waitFor()
  assert.equal(await page.locator('[data-word="word0"] .marks button').isDisabled(), true)
  await key('n')
  await page.locator('textarea:focus').waitFor()
  await key('Escape')
  await fold.click()
  await settle()
  await key('Escape')
  await switchView('browse')
  assert.ok(await page.locator('nav:not([inert])').count())
  await page.getByText('开始背诵').click()
  await switchView('study')
  assert.equal((await read()).word, 'word11')
  await page.getByRole('button', { name: /退出背诵/ }).click()
  await switchView('browse')
  assert.deepEqual(errors, [])
  console.log('PASS retry, jump, review, shortcut, exit and restart')
} catch (e) {
  console.error(errors)
  throw e
} finally {
  await browser.close()
}
