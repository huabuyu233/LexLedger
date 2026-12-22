import { isTauri, invoke } from '@tauri-apps/api/core'
import { createStore } from 'idb-keyval'
import type { Batch, Store } from './core/store.ts'
export const desktop = isTauri()
export const dataDirectory = () => invoke<string>('data_directory')
export const pickDataDirectory = () => invoke<string | null>('pick_data_directory')
export const changeDataDirectory = (directory: string, existing: boolean) =>
  invoke<void>('change_data_directory', { directory, existing })
export function storage(): Store {
  if (desktop)
    return {
      read: () => invoke('read_library'),
      commit: (revision, batch) => invoke('save_library', { revision, batch }),
    }
  const transact = createStore('lexledger-v1', 'records')
  return {
    read: () =>
      transact(
        'readonly',
        (s) =>
          new Promise<[number, Batch]>((resolve, reject) => {
            const k = s.getAllKeys(),
              v = s.getAll()
            s.transaction.onabort = () => reject(s.transaction.error)
            s.transaction.oncomplete = () => {
              const rows = k.result.map((key, i) => [String(key), v.result[i]] as [string, string])
              resolve([
                Number(rows.find(([key]) => key === 'revision')?.[1] || 0),
                rows.filter(([key]) => key !== 'revision'),
              ])
            }
          }),
      ),
    commit: (revision, batch) =>
      transact(
        'readwrite',
        (s) =>
          new Promise<number>((resolve, reject) => {
            const r = s.get('revision')
            s.transaction.onabort = () =>
              reject(s.transaction.error || Error('另一个窗口已更新数据，请重新打开。'))
            s.transaction.oncomplete = () => resolve(revision + 1)
            r.onsuccess = () => {
              if (Number(r.result || 0) !== revision) {
                s.transaction.abort()
                return
              }
              batch.forEach(([key, value]) => s.put(value, key))
              s.put(String(revision + 1), 'revision')
            }
          }),
      ),
  }
}
