import { invoke } from '@tauri-apps/api/core'
import { useEffect, useRef, useState } from 'react'
import { native } from './apiClient'
import { readReply } from './desktopLedger'

const key = 'lexledger.sync.device.v1'
export type Saved = {
  syncPath?: string
  backupPath?: string
  id: string
  label: string
  sealed: number[]
}
export type Directories = {
  interval?: number
  keep?: number
  active: string
  entries: Saved[]
  audio?: { id: string; directory: string }
}
export type SyncRequest = {
  review?: Prompt
}
type Decision = { token: string; choice: 'local' | 'cloud' }
type Prompt = {
  status: 'confirm' | 'conflict'
  token: string
  localModifiedMs: number | null
  cloudModifiedMs: number | null
  newer: 'local' | 'cloud' | 'same' | 'unknown'
  localChanges: number
  cloudChanges: number
  conflicts: number
  emptyCloud: boolean
}
type Result =
  | Prompt
  | { status: 'equal' | 'synced' | 'deferred'; received: number; sent: number; deferred: number }

// usable without returning any decrypted credentials to the webview.
export function deviceDirectories(): Directories {
  try {
    const data = JSON.parse(localStorage.getItem(key) || 'null')
    if (Array.isArray(data) && data.length) {
      return { active: 'legacy', entries: [{ id: 'legacy', label: '原有连接', sealed: data }] }
    }
    if (data && Array.isArray(data.entries) && typeof data.active === 'string') {
      const audio =
        data.audio &&
        typeof data.audio.id === 'string' &&
        typeof data.audio.directory === 'string' &&
        data.entries.some((e: Saved) => e.id === data.audio.id)
          ? data.audio
          : undefined
      return { ...data, audio }
    }
  } catch {
    // Storage may be unavailable. Manual sync remains usable.
  }
  return { active: '', entries: [] }
}

export function hasDeviceConnection() {
  const { entries, active } = deviceDirectories()
  return entries.some((entry) => entry.id === active)
}

export function storeDirectories(data: Directories, replaceId?: string) {
  // A settings form can outlive a background token rotation.
  const latest = deviceDirectories()
  data.entries = data.entries.map((e) => {
    const saved = latest.entries.find((s) => s.id === e.id)
    return saved && e.id !== replaceId && e.label.startsWith('OneDrive · ')
      ? { ...e, sealed: saved.sealed }
      : e
  })
  if (data.entries.length) localStorage.setItem(key, JSON.stringify(data))
  else localStorage.removeItem(key)
  return data
}

export async function saveServer(name: string, target: object, protocol: string, id?: string) {
  const sealed = await invoke<number[]>('protect_sync_target', { target: JSON.stringify(target) })
  return saveSealedServer(name, sealed, protocol, id)
}
export function saveSealedServer(name: string, sealed: number[], protocol: string, id?: string) {
  const data = deviceDirectories()
  if (
    id &&
    (id === data.active ||
      id === data.audio?.id ||
      data.entries.find((e) => e.id === id)?.backupPath !== undefined)
  )
    throw Error('服务器使用中')
  const saved: Saved = {
    id: id || crypto.randomUUID(),
    label: protocol + ' · ' + name.trim(),
    sealed,
    syncPath: '',
  }
  data.entries = id ? data.entries.map((e) => (e.id === id ? saved : e)) : [...data.entries, saved]
  return storeDirectories(data, id)
}
const refreshing = new Map<string, Promise<number[]>>()
export async function serverCredentials(entry: Saved) {
  if (!entry.label.startsWith('OneDrive · ')) return entry.sealed
  const running = refreshing.get(entry.id)
  if (running) return running
  const task = (async () => {
    const current = deviceDirectories().entries.find((e) => e.id === entry.id)
    if (!current) throw Error('服务器已移除')
    const { sealed } = await invoke<{ sealed?: number[] }>('onedrive_refresh', {
      sealed: current.sealed,
    })
    if (!sealed) return current.sealed
    const data = deviceDirectories()
    const saved = data.entries.find((e) => e.id === entry.id)
    if (!saved || JSON.stringify(saved.sealed) !== JSON.stringify(current.sealed))
      throw Error('服务器已更改')
    saved.sealed = sealed
    storeDirectories(data, saved.id)
    return sealed
  })()
  refreshing.set(entry.id, task)
  try {
    return await task
  } finally {
    refreshing.delete(entry.id)
  }
}
export async function serverCall<T>(entry: Saved, method: string, params: object) {
  return readReply<T>(
    await invoke<string>('saved_server_call', {
      sealed: await serverCredentials(entry),
      method,
      params,
    }),
  )
}
async function check(decision?: Decision, background = false, deferIncoming = false) {
  const { entries, active } = deviceDirectories()
  const entry = entries.find((e) => e.id === active)
  if (!entry) throw Error('无法读取或保存本机同步凭据')
  return serverCall<Result>(entry, 'sync_check', {
    directory: entry.syncPath,
    decision,
    background,
    deferIncoming,
  })
}
let paused = false,
  retrying = false,
  running = false,
  dirty = false,
  backing = false
export function backgroundNotice() {
  if (paused) return '自动同步已暂停，点击“立即检查”可恢复。'
  return retrying ? '上次检查未完成，将自动重试。' : ''
}
export async function checkInBackground(review: (prompt: Prompt) => void, defer = false) {
  if (!native || paused || !hasDeviceConnection()) return
  if (running) {
    dirty = true
    return
  }
  const ledger = native
  const id = deviceDirectories().active
  running = true
  try {
    const result = await check(undefined, true, defer || !!ledger.session)
    retrying = false
    if (deviceDirectories().active !== id) return
    if ('token' in result) {
      paused = true
      if (result.status === 'conflict') review(result)
    } else if (result.received && !ledger.session) {
      await ledger.load()
      ledger.onChange()
    }
  } catch {
    retrying = true
  } finally {
    running = false
    if (dirty) {
      dirty = false
      window.dispatchEvent(new Event('lexledger-change'))
    }
  }
}
export async function backupsDue(force = false) {
  if (backing) return
  backing = true
  try {
    const data = deviceDirectories()
    for (const entry of data.entries.filter((e) => e.backupPath !== undefined)) {
      if (
        !deviceDirectories().entries.some(
          (e) => e.id === entry.id && e.backupPath === entry.backupPath,
        )
      )
        continue
      let note: string
      try {
        const result = await serverCall<{ lastMs: number; cleanupPending?: number }>(
          entry,
          'cloud_backup',
          {
            directory: entry.backupPath,
            intervalHours: data.interval ?? 24,
            keep: data.keep ?? 30,
            force,
          },
        )
        note =
          '上次备份 ' + time(result.lastMs) + (result.cleanupPending ? ' · 部分旧备份未清理' : '')
      } catch {
        note = '备份失败，请检查目录与权限，将自动重试。'
      }
      localStorage.setItem('lexledger.backup.' + entry.id, note)
      window.dispatchEvent(new Event('lexledger-backup'))
    }
  } finally {
    backing = false
  }
}
function time(ms: number | null) {
  return ms ? new Date(ms).toLocaleString('zh-CN', { hour12: false }) : '时间未知'
}

export function DeviceSync({ request, close }: { request: SyncRequest; close: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const started = useRef(false)
  const [prompt, setPrompt] = useState<Prompt | undefined>(request.review)
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(!request.review)
  async function run(decision?: Decision) {
    setBusy(true)
    setPrompt(undefined)
    try {
      const result = await check(decision)
      paused = 'token' in result || result.deferred > 0
      retrying = false
      if ('token' in result) {
        setPrompt(result)
      } else {
        if (result.received) await native!.load()
        setMessage(
          result.status === 'equal'
            ? '本地与云端一致。'
            : `已下载 ${result.received} 项，上传 ${result.sent} 项。` +
                (result.deferred ? `另有 ${result.deferred} 项本地改动暂未上传。` : ''),
        )
      }
    } catch (error) {
      const text = String(error)
      const known = [
        '云端目录已关联其他存档',
        '无法读取或保存本机同步凭据',
        'WebDAV 认证失败',
        'SFTP 认证失败',
        '无法建立 SSH 连接',
        '本机 SSH 连接失败，请检查 OpenSSH、主机信任和免密登录',
        '本机 SSH 配置已变更，请重新选择',
        '无法访问 SFTP 专用目录，请检查路径和权限',
        '远端数据缺失、损坏或版本不兼容',
        '连接超时',
        '目录不存在',
        '无法访问 SFTP 目录',
        '无法创建默认目录',
        'SFTP 请使用以 / 开头的绝对路径',
        '本次同步包过大',
        '请先结束背诵再同步',
      ]
      const reason =
        known.find((s) => text.includes(s)) || text.match(/WebDAV 返回 HTTP \d{3}/)?.[0]
      setMessage((reason || '同步未完成，请检查网络和连接设置') + '。可继续使用本地词书。')
    } finally {
      setBusy(false)
    }
  }
  useEffect(() => {
    if (started.current) return
    started.current = true
    dialog.current?.showModal()
    if (!request.review) void run()
  }, [])
  return (
    <dialog
      className="device-sync"
      aria-label="云同步"
      ref={dialog}
      onCancel={(event) => {
        event.preventDefault()
        if (!busy) close()
      }}
    >
      <h2>
        {busy
          ? '正在校验云端存档…'
          : prompt?.conflicts
            ? '选择要保留的记录'
            : prompt
              ? '上传本地改动？'
              : '云同步'}
      </h2>
      {message && <p role="status">{message}</p>}
      {prompt && (
        <>
          <p>
            {prompt.conflicts
              ? `两端有 ${prompt.conflicts} 项冲突。选择的版本将替换另一端的冲突项。`
              : prompt.emptyCloud
                ? '云端还没有存档。确认后将上传本机词书和学习记录。'
                : prompt.cloudChanges
                  ? '两端改动可以合并。确认后会下载云端改动并上传本地改动。'
                  : '本机有尚未上传的改动。'}
          </p>
          <dl>
            <dt>本地{prompt.newer === 'local' && '（较新）'}</dt>
            <dd>
              {time(prompt.localModifiedMs)} · {prompt.localChanges} 项
            </dd>
            <dt>云端{prompt.newer === 'cloud' && '（较新）'}</dt>
            <dd>
              {prompt.emptyCloud
                ? '暂无存档'
                : `${time(prompt.cloudModifiedMs)} · ${prompt.cloudChanges} 项`}
            </dd>
          </dl>
          {!!prompt.conflicts && <p>使用云端时，其余本地改动暂不上传。</p>}
        </>
      )}
      {!busy && (
        <div className="sync-buttons">
          <button onClick={close}>{prompt ? '暂不同步' : '关闭'}</button>
          {prompt && (
            <button
              className={prompt.conflicts ? 'add' : 'primary'}
              onClick={() => run({ token: prompt.token, choice: 'local' })}
            >
              {prompt.conflicts ? '保留本地并上传' : '确认上传'}
            </button>
          )}
          {!!prompt?.conflicts && (
            <button
              className="primary"
              onClick={() => run({ token: prompt.token, choice: 'cloud' })}
            >
              使用云端
            </button>
          )}
        </div>
      )}
    </dialog>
  )
}
