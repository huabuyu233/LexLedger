import { chromium } from 'playwright-core'
import { mkdirSync, mkdtempSync, copyFileSync, existsSync, writeFileSync } from 'node:fs'
import { createServer as createHttpServer } from 'node:http'
import { resolve } from 'node:path'
import { spawn, execFileSync } from 'node:child_process'
import { createServer } from 'node:net'
import { setTimeout as pause } from 'node:timers/promises'
import { once } from 'node:events'
import assert from 'node:assert/strict'

const temp = resolve('.local', 'tmp')
mkdirSync(temp, { recursive: true })
const dir = mkdtempSync(resolve(temp, 'smoke-'))
const exe = resolve(dir, 'LexLedger.exe')
copyFileSync(process.env.LEXLEDGER_TEST_EXE || 'release/单词簿.exe', exe)
writeFileSync(resolve(dir, 'portable.flag'), 'Isolated smoke test')
console.log(dir)
async function run(check) {
  const socket = createServer()
  socket.listen(0, '127.0.0.1')
  await once(socket, 'listening')
  const port = socket.address().port
  socket.close()
  const endpoint = 'http://127.0.0.1:' + port
  const child = spawn(exe, [], {
    cwd: dir,
    windowsHide: true,
    env: {
      ...process.env,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
        '--remote-debugging-port=' + port + ' --remote-debugging-address=127.0.0.1',
    },
  })
  let browser, page
  try {
    const exit = once(child, 'exit')
    for (let i = 0; i < 100; i++) {
      if (child.exitCode !== null) throw Error('exit ' + child.exitCode)
      if (
        await fetch(endpoint + '/json/version')
          .then((r) => r.ok)
          .catch(() => false)
      )
        break
      await pause(120)
    }
    browser = await chromium.connectOverCDP(endpoint, { timeout: 5000 })
    const ctx = browser.contexts()[0]
    page = ctx.pages()[0] || (await ctx.waitForEvent('page', { timeout: 5000 }))
    page.setDefaultTimeout(5000)
    page.on('pageerror', (err) => console.error(err.message))
    await page.locator('.app').waitFor()
    await page.evaluate(() => {
      window.modeAnimations = []
      document.addEventListener('animationstart', (e) => {
        if (e.animationName === 'page-in' || e.animationName === 'page-out')
          window.modeAnimations.push(e.animationName)
      })
    })
    assert.ok(existsSync(resolve(dir, 'data', 'user_data.db')))
    await check(page)
    execFileSync(
      'pwsh.exe',
      [
        '-NoProfile',
        '-Command',
        'if(!(Get-Process -Id ' + child.pid + ').CloseMainWindow()){exit 1}',
      ],
      { windowsHide: true },
    )
    await Promise.race([
      exit,
      pause(6000, undefined, { ref: false }).then(() => {
        throw Error('window did not close')
      }),
    ])
    assert.equal(child.exitCode, 0)
  } catch (err) {
    if (page && !page.isClosed())
      console.log((await page.locator('body').innerText()).slice(0, 450))
    throw err
  } finally {
    await browser?.close()
    if (child.exitCode === null) child.kill()
  }
}
await run(async (page) => {
  await page.getByLabel('粘贴词表').fill('单词\t释义\nbank\t银行\nbank\t岸\nother\t其他')
  await page.getByText('新建词书').click()
  await page.getByText('开始背诵').click()
  await page.locator('.stage').waitFor()
  console.log(
    'WebView reduced motion',
    await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches),
  )
  await page.waitForFunction(() => !document.documentElement.dataset.switching)
  assert.deepEqual(await page.evaluate(() => window.modeAnimations.sort()), ['page-in', 'page-out'])
  await page.keyboard.press('e')
  await page.keyboard.press('w')
  await page.getByTitle('改判此词').first().click()
  await page.keyboard.press('n')
  await page.locator('.answer textarea:focus').fill('跨进程持久化')
  await page.screenshot({ path: resolve(dir, 'native-study.png') })
})
await run(async (page) => {
  await page.getByText('开始背诵').waitFor()
  await page.getByLabel('bank助记').waitFor()
  assert.equal(await page.getByLabel('bank助记').inputValue(), '跨进程持久化')
  assert.equal(await page.getByLabel('bank释义').inputValue(), '银行、岸')
  assert.equal(await page.locator('.read .good').count(), 1)
  await page.getByText('开始背诵').click()
  await page.locator('.stage').waitFor()
  assert.equal(await page.locator('.active').getAttribute('data-word'), 'other')
  await page.getByRole('button', { name: /退出背诵/ }).click()
  await page.getByText('开始背诵').waitFor()
  await page.waitForFunction(() => !document.documentElement.dataset.switching)
  assert.ok(
    await page.evaluate(
      () => window.modeAnimations.filter((name) => name === 'page-in').length >= 2,
    ),
  )
  await page.getByText('学习设置', { exact: true }).click()
  await page.getByLabel('音标偏好').selectOption('uk')
  await page.getByLabel('设置快捷键 记得').click()
  await page.keyboard.press('r')
  await page.keyboard.press('Escape')
})
await run(async (page) => {
  await page.getByText('学习设置', { exact: true }).click()
  assert.equal(await page.getByLabel('音标偏好').inputValue(), 'uk')
  assert.equal(await page.getByLabel('设置快捷键 记得').locator('kbd').textContent(), 'R')
  await page.getByLabel('音标偏好').selectOption('us')
  const path = page.getByLabel('学习数据目录', { exact: true })
  await path.fill(resolve(dir, '迁移后的数据'))
  await Promise.all([
    page.waitForEvent('load'),
    page.getByText('迁移当前数据', { exact: true }).click(),
  ])
  await page.getByText('开始背诵').waitFor()
  assert.equal(await page.getByLabel('bank助记').inputValue(), '跨进程持久化')
  assert.ok(existsSync(resolve(dir, '迁移后的数据', 'user_data.db')))
  assert.ok(existsSync(resolve(dir, 'data', 'user_data.db')))
})
await run(async (page) => {
  assert.equal(await page.getByLabel('bank助记').inputValue(), '跨进程持久化')
  await page.getByText('学习设置', { exact: true }).click()
  const path = page.getByLabel('学习数据目录', { exact: true })
  await page.waitForFunction(
    () => !!document.querySelector('input[aria-label="学习数据目录"]')?.value,
  )
  assert.equal(await path.inputValue(), resolve(dir, '迁移后的数据'))
  await path.fill(resolve(dir, 'data'))
  await page.getByText('迁移当前数据', { exact: true }).click()
  await page.getByText(/该文件夹已有学习数据/).waitFor()
  await page.getByText('打开已有数据', { exact: true }).click()
  await page.getByText('取消', { exact: true }).click()
  assert.equal(await path.inputValue(), resolve(dir, 'data'))
  await page.getByText('打开已有数据', { exact: true }).click()
  await Promise.all([
    page.waitForEvent('load'),
    page.getByText('确认打开', { exact: true }).click(),
  ])
  await page.getByText('开始背诵').waitFor()
  assert.equal(await page.getByLabel('bank助记').inputValue(), '跨进程持久化')
  await page.getByText('学习设置', { exact: true }).click()
  await page.waitForFunction(
    () => !!document.querySelector('input[aria-label="学习数据目录"]')?.value,
  )
  assert.equal(await path.inputValue(), resolve(dir, 'data'))
  await page.keyboard.press('Escape')
})
console.log('PASS desktop restart, SQLite persistence and data directory migration')
await run(async (page) => {
  assert.ok(existsSync(resolve(dir, 'data', 'base_lexicon.db')))
  const click = (text) => page.getByText(text, { exact: true }).first().click()
  const modes = page.getByRole('group', { name: '选择背诵模式' })
  const start = page.getByRole('button', { name: '开始背诵' })
  const selectMode = async (name) => {
    await modes.getByRole('button', { name }).click()
    assert.equal(await modes.getByRole('button', { pressed: true }).getByText(name).isVisible(), true)
    assert.equal(await start.isVisible(), true)
  }
  await page.getByLabel('bank助记').waitFor()
  assert.equal(await modes.getByRole('button').count(), 3)
  await selectMode('乱序背诵')
  // A single successful answer does not meet the seven-day threshold.
  assert.equal(await start.isDisabled(), true)
  await selectMode('快速刷词')
  assert.equal(await start.isEnabled(), true)
  await page.getByLabel('bank助记').waitFor()
  await start.click()
  await page.locator('.speed-strip strong', { hasText: 'bank' }).waitFor()
  await page.keyboard.press('Space')
  await page.locator('.speed-answer', { hasText: '跨进程持久化' }).waitFor()
  await page.screenshot({ path: resolve(dir, 'windows-quick-peek.png') })
  await page.keyboard.press('Space')
  await page.locator('.speed-answer p').waitFor({ state: 'hidden' })
  await page.keyboard.press('ArrowRight')
  await page.locator('.speed-strip strong', { hasText: 'other' }).waitFor()
  await page.screenshot({ path: resolve(dir, 'windows-quick.png') })
  await page.keyboard.press('Escape')
  await modes.getByRole('button', { name: '快速刷词', pressed: true }).waitFor()
  await start.click()
  await page.locator('.speed-strip strong', { hasText: 'other' }).waitFor()
  await click('从头开始')
  await page.locator('.speed-strip strong', { hasText: 'bank' }).waitFor()
  await page.keyboard.press('Escape')
  await selectMode('正序背诵')
  assert.equal(await start.isEnabled(), true)
  await page.getByLabel('bank助记').waitFor()
  await page.locator('.read[data-word=bank]').getByTitle('标星', { exact: true }).click()
  await page.locator('.read[data-word=bank]').getByTitle('取消标星').waitFor()
  const xs = () =>
    page
      .locator('.tabs button')
      .evaluateAll((nodes) => nodes.map((n) => n.offsetLeft))
  const positions = await xs()
  await click('标星')
  await page.locator('.toolbar-context span', { hasText: '1 词' }).waitFor()
  assert.deepEqual(await xs(), positions)
  await click('全部')
  await page.getByLabel('other助记').waitFor()
  await click('导入词书')
  await page
    .locator('dialog input[type=file]')
    .setInputFiles({
      name: 'native.tsv',
      mimeType: 'text/plain',
      buffer: Buffer.from(
        'word\tmeaning\tunit\nwater\t水\tUnit 01 - Lesson 01\nwater\t水域\tUnit 02\nriver\t河\tUnit 02',
      ),
    })
  await page.locator('.preview strong', { hasText: '2 词' }).waitFor()
  await click('新建词书')
  await page.getByLabel('water释义').waitFor()
  assert.equal(await page.getByLabel('water释义').inputValue(), '水、水域')
  await page.screenshot({ path: resolve(dir, 'windows-browse.png') })

  // Advance only this WebView's clock to make water eligible for its first shuffled session.
  for (let round = 0; round < 4; round++) {
    await page.clock.setFixedTime(new Date(Date.now() - (3 - round) * 14 * 86_400_000))
    await selectMode('正序背诵')
    await start.click()
    await page.locator('.active[data-word=water]').getByRole('button', { name: /记得/ }).click()
    await page.locator('.answer[data-word=water]').waitFor()
    await page.getByRole('button', { name: /退出背诵/ }).click()
    await selectMode('乱序背诵')
    if (await start.isEnabled()) break
  }
  assert.equal(await start.isEnabled(), true)
  await start.click()
  await page.locator('.study-toolbar strong', { hasText: '乱序背诵' }).waitFor()
  await page.locator('.active[data-word=water]').waitFor()
  await page.getByRole('button', { name: /退出背诵/ }).click()
  await start.waitFor()
})
console.log('PASS native import, ordered and shuffled study, quick resume and filters')
if (process.env.LEXLEDGER_MODES_ONLY === '1') process.exit(0)

await run(async (page) => {
  const click = (text) => page.getByText(text, { exact: true }).first().click()
  await click('学习设置')
  await page.locator('summary', { hasText: '云同步' }).click()
  await page.getByLabel('WebDAV 专用目录地址').fill('http://127.0.0.1:1/dav')
  await page.getByText(/我了解 HTTP/).waitFor()
  await page.getByLabel('同步方式').selectOption('sftp')
  await page.getByLabel('认证方式').selectOption('key')
  await page.getByLabel('私钥口令').waitFor()
  await page.locator('summary', { hasText: '云同步' }).click()
  await page.locator('summary', { hasText: '创建档案或配对其他设备' }).click()
  await page.getByLabel('档案名称').fill('第二位用户')
  await page.getByRole('button', { name: '创建档案', exact: true }).click()
  await page.getByText(/档案已创建/).waitFor()
  await click('切换')
  await Promise.all([page.waitForEvent('load'), click('确认切换')])
  await page.getByText('导入第一本词书').waitFor()
  await click('学习设置')
  await page.getByText('当前档案 第二位用户').waitFor()
  await page.getByLabel('选择档案').selectOption({ index: 0 })
  await click('切换')
  await Promise.all([page.waitForEvent('load'), click('确认切换')])
  await page.getByLabel('water释义').waitFor()
})
console.log('PASS profiles and sync settings')

// A private, in-memory DAV directory. Never use a developer's actual credentials.
const files = new Map()
const requests = []
const dav = createHttpServer(async (req, res) => {
  const name = req.url
  requests.push(name)
  if (req.method === 'PUT') {
    const chunks = []
    for await (const chunk of req) chunks.push(chunk)
    files.set(name, Buffer.concat(chunks))
    res.writeHead(201).end()
  } else if (req.method === 'MOVE' && files.has(name)) {
    const dest = new URL(req.headers.destination).pathname
    if (files.has(dest)) return res.writeHead(412).end()
    files.set(dest, files.get(name))
    files.delete(name)
    res.writeHead(201).end()
  } else if (files.has(name)) {
    res.writeHead(200, { 'Last-Modified': new Date().toUTCString() }).end(files.get(name))
  } else res.writeHead(404).end()
})
dav.listen(0, '127.0.0.1')
await once(dav, 'listening')
async function openSync(page) {
  await page.getByText('学习设置', { exact: true }).click()
  await page.locator('summary', { hasText: '云同步' }).click()
  await page.getByText(/请尽量一次只在一台设备上学习/).waitFor()
}
async function addDirectory(page, label, path) {
  await page.getByLabel('连接备注').fill(label)
  await page.getByLabel('WebDAV 专用目录地址').fill('http://127.0.0.1:' + dav.address().port + path)
  await page.getByLabel(/我了解 HTTP/).check()
  await page.getByLabel('账号', { exact: true }).fill('test')
  await page.getByLabel('密码或应用密码').fill('smoke-test-only')
  await page.getByText('立即同步', { exact: true }).click()
}
async function tick(page) {
  await page.locator('.device-sync').waitFor({state:'hidden'})
  await pause(180)
  await page.clock.fastForward(61_000)
  await pause(350)
}
try {
  await run(async (page) => {
    await page.clock.install()
    await openSync(page)
    await addDirectory(page, '一号', '/one/')
    await page.getByText('暂不同步').click()
    requests.length = 0
    await tick(page)
    assert.equal(requests.length, 0)
    assert.equal(files.size, 0)
    assert.equal(await page.evaluate(() => JSON.stringify(localStorage).includes('smoke-test-only')), false)
  })
  await run(async (page) => {
    await page.getByText('确认上传').waitFor()
    assert.equal(files.size, 0)
    await page.screenshot({ path: resolve(dir, 'windows-sync.png') })
    await page.getByText('确认上传').click()
    await page.getByText(/已下载 0 项，上传/).waitFor()
    assert.equal(files.size, 3)
  })
  await run(async (page) => {
    await page.getByLabel('water释义').waitFor()
    assert.equal(await page.locator('.device-sync').count(), 0)
    await page.clock.install()
    await openSync(page)
    await addDirectory(page, '二号', '/two/')
    await page.getByText('确认上传').click()
    await page.getByText(/已下载 0 项，上传/).waitFor()
    await page.locator('.device-sync').getByText('关闭',{exact:true}).click()
    assert.equal(files.size, 6)
    const note = page.getByLabel('water助记')
    await note.fill('后台上传')
    await note.blur()
    requests.length = 0
    await tick(page)
    assert.equal(files.size, 8)
    assert.ok(requests.every((path) => path.startsWith('/two/')))
    assert.equal(await page.locator('.device-sync').count(), 0)
    await openSync(page)
    const directory = page.getByLabel(/生效目录/)
    await directory.selectOption({label:'WebDAV · 一号'})
    await page.getByText('暂不同步').click()
    requests.length = 0
    await tick(page)
    assert.equal(requests.length,0)
    await openSync(page)
    await directory.selectOption('')
    await page.keyboard.press('Escape')
    await tick(page)
    assert.equal(requests.length,0)
  })
  await run(async (page) => {
    await page.getByLabel('water释义').waitFor()
    assert.equal(requests.length,0)
    await openSync(page)
    await page.getByLabel(/生效目录/).selectOption({label:'WebDAV · 二号'})
    await page.getByText('本地与云端一致。').waitFor()
    await page.locator('.device-sync').getByText('关闭',{exact:true}).click()
    await openSync(page)
    await page.getByText('关闭并忘记连接').click()
    assert.equal(await page.getByLabel(/生效目录/).inputValue(),'')
    assert.equal(await page.getByLabel(/生效目录/).locator('option').count(),2)
  })
  console.log('PASS encrypted startup, active-only background upload, defer, switch, pause and forget')
} finally {
  dav.close()
}
