import { chromium } from 'playwright-core'
import { mkdtempSync, copyFileSync, existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { spawn, execFileSync } from 'node:child_process'
import { createServer } from 'node:net'
import { setTimeout as pause } from 'node:timers/promises'
import { once } from 'node:events'
import assert from 'node:assert/strict'

const dir = mkdtempSync(resolve('.local', 'smoke-'))
const exe = resolve(dir, 'LexLedger.exe')
copyFileSync('release/单词簿.exe', exe)
copyFileSync('release/portable.flag', resolve(dir, 'portable.flag'))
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
    assert.ok(existsSync(resolve(dir, 'data', 'user_data.db')))
    await check(page)
    execFileSync(
      'pwsh.exe',
      ['-NoProfile', '-Command', 'if(!(Get-Process -Id ' + child.pid + ').CloseMainWindow()){exit 1}'],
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
    if (page && !page.isClosed()) console.log((await page.locator('body').innerText()).slice(0, 450))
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
  await page.keyboard.press('f')
  await page.keyboard.press('z')
  await page.keyboard.press('e')
  await page.locator('.answer textarea:focus').fill('跨进程持久化')
  await page.screenshot({ path: '.local/native-study.png' })
})
await run(async (page) => {
  await page.getByText('开始背诵').waitFor()
  assert.equal(await page.getByLabel('bank助记').inputValue(), '跨进程持久化')
  assert.equal(await page.getByLabel('bank释义').inputValue(), '银行、岸')
  assert.equal(await page.locator('.read .good').count(), 1)
  await page.getByText('开始背诵').click()
  assert.equal(await page.locator('.active').getAttribute('data-word'), 'other')
  await page.keyboard.press('Escape')
  await page.getByText('学习设置', { exact: true }).click()
  await page.getByLabel('音标偏好').selectOption('uk')
  await page.keyboard.press('Escape')
})
await run(async (page) => {
  await page.getByText('学习设置', { exact: true }).click()
  assert.equal(await page.getByLabel('音标偏好').inputValue(), 'uk')
  await page.getByLabel('音标偏好').selectOption('us')
  await page.keyboard.press('Escape')
})
console.log('PASS desktop restart and SQLite persistence')
