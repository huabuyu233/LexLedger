import { getCurrentWindow } from '@tauri-apps/api/window'
import { Ledger } from './core/ledger.ts'
import { desktop, storage } from './storage'
import { lexicon } from './lexiconAssets'
export { licenses } from './lexiconAssets'
export { sources } from './core/lexicon'
export { actions, defaultShortcuts, type Action } from './core/shortcuts'

export { desktop }
export { dataDirectory, pickDataDirectory, changeDataDirectory } from './storage'
export { parseFile, parseText } from './importers'
export { normalize, type Word, type Entry } from './core/ledger.ts'

export const db = new Ledger(storage(), lexicon)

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
