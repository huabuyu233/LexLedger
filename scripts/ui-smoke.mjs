import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { chromium } from 'playwright-core'
import { strToU8, zipSync } from 'fflate'
import initSQL from 'sql.js/dist/sql-wasm-inline.js'
import { zstdCompressSync } from 'node:zlib'
function xlsx() {
  const ns = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
  const doc = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
  const sheet =
    '<worksheet xmlns="' +
    ns +
    '"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>excel</t></is></c><c r="B1" t="inlineStr"><is><t>超越</t></is></c></row></sheetData></worksheet>'
  return zipSync({
    'xl/workbook.xml': strToU8(
      '<workbook xmlns="' +
        ns +
        '" xmlns:r="' +
        doc +
        '"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>',
    ),
    'xl/_rels/workbook.xml.rels': strToU8(
      '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="' +
        doc +
        '/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
    ),
    'xl/worksheets/sheet1.xml': strToU8(sheet),
  })
}
async function deck(modern) {
  const sql = await initSQL()
  const db = new sql.Database()
  if (modern)
    db.run("CREATE TABLE fields(ntid,ord,name);INSERT INTO fields VALUES(1,0,'Front'),(1,1,'Back')")
  else {
    db.run('CREATE TABLE col(models)')
    db.run('INSERT INTO col VALUES(?)', [
      JSON.stringify({ 1: { flds: [{ name: 'Front' }, { name: 'Back' }] } }),
    ])
  }
  db.run(
    'CREATE TABLE notes(id,mid,flds);CREATE TABLE cards(id,nid); CREATE TABLE revlog(id,cid); INSERT INTO cards VALUES(8,1); INSERT INTO revlog VALUES(1700000000000,8)',
  )
  db.run('INSERT INTO notes VALUES(1,1,?)', [
    '<b>fox</b>[sound:fox.wav]\x1f狐狸<img src="x"><script>bad()</script>',
  ])
  const data = db.export()
  db.close()
  return zipSync({
    [modern ? 'collection.anki21b' : 'collection.anki2']: modern ? zstdCompressSync(data) : data,
    0: strToU8('not media'),
  })
}
mkdirSync('.local/tmp', { recursive: true })
const browser = await chromium.launch({
  channel: 'msedge',
  headless: true,
  args: ['--disable-background-networking'],
})
const page = await browser.newPage({ viewport: { width: 880, height: 580 } })
const errors = []
page.on('pageerror', (e) => errors.push(e.message))
page.setDefaultTimeout(3500)
const label = (s) => page.getByLabel(s, { exact: true })
const tap = (s) => page.getByText(s, { exact: true }).click()
const save = async () => {
  await tap('新建词书')
  await page.locator('.read').first().waitFor()
  await page.getByText('本机自动保存').waitFor()
}
const key = (k) => page.keyboard.press(k)
const fit = async () => {
  const overflow = await page
    .locator(
      '.toolbar, .top, .row, .marks, .tools, .grade, nav, .scroll, .stage, .key-hints, .key-grid, .key-grid button',
    )
    .evaluateAll((nodes) =>
      nodes
        .filter((el) => el.scrollWidth > el.clientWidth + 2)
        .map((el) => [el.className, el.clientWidth, el.scrollWidth]),
    )
  assert.deepEqual(overflow, [])
}
try {
  await page.goto(pathToFileURL('dist/index.html').href)
  await label('粘贴词表').fill(
    '单词\t释义\t章节\nbank\t银行\tUnit 01\nbank\t河岸\tUnit 02\nbank\t银行\tUnit 02\nquux\t\tUnit 01\n' +
      ['absorb', 'accept', 'access', 'accident', 'achieve', 'adapt', 'advance', 'flee']
        .map((w) => w + '\t\tUnit 01')
        .join('\n'),
  )
  await save()
  await fit()
  assert.equal(await label('bank释义').inputValue(), '银行、河岸')
  assert.equal(await page.locator('.read').count(), 10)
  await label('bank释义').fill('堤岸')
  await page.getByTitle('标星', { exact: true }).first().click()
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  const fold = page.getByTitle('收起或展开目录')
  await fold.click()
  await page.locator('nav[inert]').waitFor({ state: 'attached' })
  await page.waitForTimeout(280)
  assert.equal(await page.locator('main').evaluate((el) => el.offsetLeft), 0)
  await fold.click()
  await page.waitForTimeout(280)
  await page.evaluate(() => {
    window.startedAnimations = []
    document.addEventListener('animationstart', (event) =>
      window.startedAnimations.push(event.animationName),
    )
  })
  await tap('开始背诵')
  await page.waitForFunction(() => window.startedAnimations.includes('focus-word'))
  await page.waitForFunction(() => !document.documentElement.dataset.switching)
  assert.equal(await fold.getAttribute('aria-expanded'), 'false')
  await key('w')
  await key('q')
  await key('w')
  assert.equal(await page.locator('.answer .bad').count(), 1)
  await key('n')
  await key('e')
  assert.equal(await page.locator('.answer').count(), 1)
  await page.locator('textarea:focus').fill('第一行\n第二行')
  await key('Control+Enter')
  await key('e')
  await key('w')
  await key('w')
  assert.equal(await page.locator('.answer .bad').count(), 2)
  await page.getByTitle('改判此词').last().click()
  await page.getByTitle('改判此词').first().click()
  assert.equal(await page.locator('.answer .good').count(), 2)
  await page.getByTitle('改判此词').first().click()
  await key('e')
  await key('e')
  await page.getByText(/错词回炉/).waitFor()
  await page.waitForTimeout(250)
  assert.ok(await page.locator('.stage').evaluate((el) => el.scrollTop > 0))
  await page.screenshot({ path: '.local/tmp/narrow.png' })
  await fit()
  await key('e')
  await tap('快捷键')
  const rebind = (name) => label('设置快捷键 ' + name).click()
  await rebind('忘了')
  await key('Escape')
  await rebind('记得')
  await key('q')
  assert.equal(await label('设置快捷键 忘了').locator('kbd').textContent(), 'E')
  await rebind('记得')
  await key('1')
  await page.waitForTimeout(250)
  await page.locator('dialog').evaluate((el) => {
    el.scrollTop = el.scrollHeight
  })
  await page.getByTitle('关闭', { exact: true }).click({ trial: true })
  await page.locator('dialog').evaluate((el) => {
    el.scrollTop = 0
  })
  await page.screenshot({ path: '.local/tmp/key-settings.png' })
  await fit()
  await key('Escape')
  assert.equal(await page.locator('.grade kbd').last().textContent(), '1')
  await key('q')
  assert.equal(await page.locator('.answer').count(), 5)
  await key('1')
  assert.equal(await page.locator('.answer .good').last().isVisible(), true)
  await page.getByRole('button', { name: /退出背诵/ }).click()
  await tap('标星')
  assert.equal(await page.locator('.read').count(), 1)
  await page.getByTitle(/^全局斩/).click()
  await tap('已斩')
  await page.getByTitle('切换主题').click()
  await page.reload()
  await page.locator('.app.dark').waitFor()
  await tap('学习设置')
  assert.equal(await label('设置快捷键 记得').locator('kbd').textContent(), '1')
  await tap('恢复默认')
  assert.equal(await label('设置快捷键 记得').locator('kbd').textContent(), 'E')
  await key('Escape')
  await tap('已斩')
  assert.equal(await label('bank助记').inputValue(), '第一行\n第二行')
  await page.setViewportSize({ width: 1250, height: 820 })
  await tap('全部')
  await page.screenshot({ path: '.local/tmp/dark.png' })
  await fit()
  await page.getByTitle('切换主题').click()
  await label('搜索本书单词、释义或助记').fill('堤岸')
  assert.equal(await page.locator('.read').count(), 1)
  console.log('PASS paste, small/large, review, retry, notes, theme, reload, filter')
  async function file(name, data, word, meaning, logs = false) {
    await tap('导入词书')
    await page
      .locator('input[type=file]')
      .setInputFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(data) })
    await page.locator('.preview,.error').first().waitFor()
    assert.equal(
      await page
        .locator('.error')
        .textContent({ timeout: 100 })
        .catch(() => ''),
      '',
    )
    if (logs) await page.getByRole('checkbox').check()
    await save()
    assert.equal(await label(word + '释义').inputValue(), meaning)
    console.log('PASS', name)
  }
  await file('one.txt', '# Unit 1\nbank\nflee', 'bank', '堤岸')
  assert.ok(await page.getByTitle(/^全局复活/).count())
  assert.equal(await page.getByTitle('取消标星').count(), 0)
  await page.getByTitle(/^全局复活/).click()
  await label('切换词书').selectOption({ index: 1 })
  assert.equal(await page.getByTitle('取消标星').count(), 1)
  await page.locator('.marks button').first().click()
  await page.getByText(/新词/).waitFor()
  await key('Escape')
  await file('two.csv', 'word,meaning\ncat,"小猫, 猫"', 'cat', '小猫, 猫')
  await file('three.tsv', '单词\t释义\ndog\t小狗', 'dog', '小狗')
  await file('four.json', JSON.stringify({ words: [{ word: 'xyz', meaning: '示例' }] }), 'xyz', '示例')
  await file('five.xlsx', xlsx(), 'excel', '超越')
  await file('old.apkg', await deck(false), 'fox', '狐狸')
  assert.equal(await page.getByText('Anki', { exact: true }).count(), 0)
  await file('modern.apkg', await deck(true), 'fox', '狐狸', true)
  await tap('Anki')
  await page.getByText(/Anki.*2023/).waitFor()
  await key('Escape')
  await tap('开始背诵')
  await page.getByText(/学习新词/).waitFor()
  await key('e')
  await tap('返回词表')
  await tap('学习设置')
  const download = page.waitForEvent('download')
  await tap('导出全部数据副本')
  assert.equal(await (await download).failure(), null)
  assert.equal(await label('音标偏好').inputValue(), 'us')
  await key('Escape')
  await file(
    'accent.json',
    JSON.stringify({ words: [{ word: 'water', meaning: '水', phonetic: '/custom/' }] }),
    'water',
    '水',
  )
  const water = page.locator('.row[data-word="water"] .term small')
  assert.match(await water.textContent(), /\/ˈwɔtɚ\//)
  await tap('学习设置')
  await label('音标偏好').selectOption('uk')
  await label('界面动效').selectOption('system')
  await key('Escape')
  assert.match(await water.textContent(), /\/ˈwɔːtə\//)
  await tap('开始背诵')
  await page.getByText(/学习新词/).waitFor()
  assert.match(await water.textContent(), /\/ˈwɔːtə\//)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  assert.equal(
    await page.locator('.active .term').evaluate((el) => getComputedStyle(el).animationName),
    'none',
  )
  await key('q')
  assert.equal(
    await page.locator('.stage').evaluate((el) => el.getAnimations({ subtree: true }).length),
    0,
  )
  await key('Escape')
  await page.reload()
  await tap('学习设置')
  assert.equal(await label('音标偏好').inputValue(), 'uk')
  await key('Escape')
  assert.match(await water.textContent(), /\/ˈwɔːtə\//)
  assert.deepEqual(errors, [])
  console.log('PASS Anki optional records, local scheduling, export')
} catch (e) {
  console.error((await page.locator('body').innerText()).slice(-550), errors)
  throw e
} finally {
  await browser.close()
}
