import { getCurrentWindow } from '@tauri-apps/api/window'
import { Ledger } from './core/ledger.ts'
import { desktop, storage } from './storage'
import { previewLexicon } from './lexiconAssets'
import { DesktopLedger } from './desktopLedger'
export { desktopCall, prepareFile, type Draft } from './desktopLedger'
export { licenses } from './lexiconAssets'
export { sources } from './core/lexicon'
export { actions, defaultShortcuts, type Action } from './core/shortcuts'

export { desktop }
export { dataDirectory, pickDataDirectory, changeDataDirectory } from './storage'
export { parseFile, parseText } from './importers'
export { normalize, type Word, type Entry } from './core/ledger.ts'

export const native = desktop ? new DesktopLedger() : undefined
export const db = native ?? new Ledger(storage(), previewLexicon())

export async function initialize() {
  await db.load()
  if (desktop) {
    await getCurrentWindow().onCloseRequested(async (event) => {
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
      await db.flush()
      if (db.error && !(await window.confirm('还有修改未保存。确定放弃这些修改并退出吗？'))) {
        event.preventDefault()
      }
    })
  }
}
