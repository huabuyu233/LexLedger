import { useEffect, useState } from 'react'
import { Folder, FolderPlus, ChevronRight, CloudUpload, Clock, Volume2 } from 'lucide-react'
import {
  type Saved,
  type Directories,
  serverCall,
  storeDirectories,
  backgroundNotice,
  backupsDue,
} from './DeviceSync'

function FolderPicker({
  entry,
  initial,
  choose,
}: {
  entry: Saved
  initial: string
  choose: (path?: string) => void
}) {
  const [path, setPath] = useState(initial)
  const [folders, setFolders] = useState<string[]>([])
  const [name, newName] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function open(next: string, create?: string) {
    setBusy(true)
    setError('')
    try {
      const request = (p: string, n?: string) =>
        serverCall<{ path: string; folders: string[] }>(entry, 'remote_directory', {
          path: p,
          create: n,
        })
      const result = await request(next, create)
      const list = create ? await request(result.path) : result
      setPath(list.path)
      setFolders(list.folders)
      newName('')
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  useEffect(() => {
    void open(initial)
  }, [])
  const parts = path.split('/').filter(Boolean)
  return (
    <fieldset disabled={busy} className="remote-picker">
      <strong>{entry.label}</strong>
      <div className="profile-sync-row">
        <button onClick={() => void open('/')}>根目录</button>
        {parts.map((n, i) => (
          <button key={i} onClick={() => void open('/' + parts.slice(0, i + 1).join('/'))}>
            {n}
          </button>
        ))}
      </div>
      <div className="remote-rows">
        {folders.map((n) => (
          <button key={n} onClick={() => void open(path.replace(/\/$/, '') + '/' + n)}>
            <Folder size={16} />
            {n}
            <ChevronRight size={15} />
          </button>
        ))}
        {busy ? '正在读取…' : !error && !folders.length ? '此目录为空' : ''}
      </div>
      <div className="profile-sync-row">
        <label className="profile-sync-field">
          <input placeholder="文件夹名称" value={name} onChange={(e) => newName(e.target.value)} />
        </label>
        <button disabled={!name.trim()} onClick={() => void open(path, name)}>
          <FolderPlus size={15} />
          新建并进入
        </button>
      </div>
      {error && <small role="alert">{error}</small>}
      <div className="profile-sync-row">
        <button onClick={() => choose()}>取消</button>
        <button className="primary" disabled={!path || !!error} onClick={() => choose(path)}>
          使用此目录
        </button>
      </div>
    </fieldset>
  )
}
export function CloudChoices({
  data,
  update,
  check,
  backup = false,
}: {
  data: Directories
  update: (v: Directories) => void
  check: () => void
  backup?: boolean
}) {
  const [draft, set] = useState(data)
  const [picker, browse] = useState('')
  const [note, say] = useState('')
  const [, refresh] = useState(0)
  useEffect(() => {
    set(data)
    say('')
  }, [data])
  useEffect(() => {
    const cb = () => refresh((i) => i + 1)
    window.addEventListener('lexledger-backup', cb)
    return () => window.removeEventListener('lexledger-backup', cb)
  }, [])
  const attr = backup ? 'backupPath' : 'syncPath'
  const change = (id: string, path?: string) =>
    set({ ...draft, entries: draft.entries.map((e) => (e.id === id ? { ...e, [attr]: path } : e)) })
  const selected = (e: Saved) => (backup ? e.backupPath !== undefined : e.id === draft.active)
  function save() {
    const clean = (v: string) => v.trim().split('/').filter(Boolean).join('/')
    const entries = draft.entries.map((e) => ({
      ...e,
      syncPath: e.syncPath?.trim(),
      backupPath: e.backupPath?.trim(),
    }))
    for (const e of entries) {
      if (
        e.id === draft.active &&
        e.backupPath !== undefined &&
        e.syncPath !== undefined &&
        clean(e.syncPath || '单词簿/同步') === clean(e.backupPath || '单词簿/备份')
      )
        return say('同步和备份请使用不同目录。')
      const path = e[attr]
      if (
        selected(e) &&
        path &&
        (path.includes('://') ||
          path.includes('\\') ||
          path.split('/').some((n) => n === '.' || n === '..') ||
          (e.label.startsWith('SFTP') && !path.startsWith('/')))
      )
        return say('请检查路径，SFTP 需使用绝对路径。')
    }
    update(storeDirectories({ ...draft, entries }))
    if (backup) void backupsDue()
    else if (draft.active) check()
  }
  const picked = draft.entries.find((e) => e.id === picker)
  const title = backup ? '定时备份' : '实时同步'
  if (!data.entries.length) return <p className="profile-sync-hint">{title} · 请先添加文件服务器</p>
  return (
    <details>
      <summary>
        {backup ? <Clock /> : <CloudUpload />}
        {title} ·{' '}
        {backup
          ? data.entries.filter((e) => e.backupPath !== undefined).length + ' 台'
          : data.entries.find((e) => e.id === data.active)?.label || '未开启'}
      </summary>
      <div className="profile-sync-content">
        {picked ? (
          <FolderPicker
            entry={picked}
            initial={picked[attr] || ''}
            choose={(v) => {
              if (v !== undefined) change(picker, v)
              browse('')
            }}
          />
        ) : (
          <>
            {backup ? (
              <small>可选择多台服务器。运行期间定时备份，错过的任务会在下次启动补做。</small>
            ) : (
              <>
                <p className="profile-sync-hint profile-sync-confirm">
                  请尽量一次只在一台设备上学习，换设备前先同步。
                </p>
                <label>
                  <input
                    type="radio"
                    checked={!draft.active}
                    onChange={() => set({ ...draft, active: '' })}
                  />{' '}
                  关闭实时同步
                </label>
              </>
            )}
            {draft.entries.map((e) => (
              <div key={e.id}>
                <label>
                  <input
                    type={backup ? 'checkbox' : 'radio'}
                    checked={selected(e)}
                    onChange={(ev) =>
                      backup
                        ? change(e.id, ev.target.checked ? '' : undefined)
                        : set({ ...draft, active: e.id })
                    }
                  />{' '}
                  {e.label}
                </label>
                {selected(e) && (
                  <>
                    <div className="profile-sync-row">
                      <label className="profile-sync-field">
                        {backup ? '备份目录' : '同步目录'}
                        <input
                          placeholder={
                            e[attr] === undefined
                              ? '沿用旧连接目录'
                              : '默认 · 单词簿/' + (backup ? '备份/' : '同步/')
                          }
                          value={e[attr] ?? ''}
                          onChange={(ev) => change(e.id, ev.target.value)}
                        />
                      </label>
                      <button onClick={() => browse(e.id)}>浏览</button>
                      {e[attr] && <button onClick={() => change(e.id, '')}>恢复默认</button>}
                    </div>
                    {backup && <small>{localStorage.getItem('lexledger.backup.' + e.id)}</small>}
                  </>
                )}
              </div>
            ))}
            {backup && draft.entries.some((e) => selected(e)) && (
              <div className="profile-sync-row">
                <label>
                  备份间隔{' '}
                  <select
                    value={draft.interval ?? 24}
                    onChange={(e) => set({ ...draft, interval: Number(e.target.value) })}
                  >
                    {[1, 6, 24, 168].map((h) => (
                      <option key={h} value={h}>
                        {h === 168 ? '每周' : h === 24 ? '每天' : h + ' 小时'}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  保留{' '}
                  <select
                    value={draft.keep ?? 30}
                    onChange={(e) => set({ ...draft, keep: Number(e.target.value) })}
                  >
                    {[7, 15, 30, 60, 90].map((n) => (
                      <option key={n} value={n}>
                        {n} 份
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            )}
            <small>留空使用默认目录，也可粘贴路径。{!backup && backgroundNotice()}</small>
            {note && <span role="alert">{note}</span>}
            <div className="profile-sync-row">
              <button className="primary" onClick={save}>
                保存设置
              </button>
              {!backup && data.active && <button onClick={check}>立即检查</button>}
              {backup && data.entries.some((e) => e.backupPath !== undefined) && (
                <button onClick={() => void backupsDue(true)}>立即备份</button>
              )}
            </div>
          </>
        )}
      </div>
    </details>
  )
}

export function AudioChoice({
  data,
  update,
}: {
  data: Directories
  update: (v: Directories) => void
}) {
  const [draft, set] = useState(data)
  const [picker, browse] = useState('')
  const [note, say] = useState('')
  useEffect(() => {
    set(data)
    say('')
  }, [data])
  const picked = draft.entries.find((e) => e.id === picker)
  const audio = draft.audio
  function save() {
    const current = draft.audio
    if (current) {
      const entry = draft.entries.find((e) => e.id === current.id)
      const path = current.directory.trim()
      if (!entry) return say('请选择用于单词发音的服务器。')
      if (!path)
        return say('请选择包含 metadata.jsonl 和 audio 的 wiktionary-ipa-audio-en 根目录。')
      if (
        path.includes('://') ||
        path.includes('\\') ||
        path.split('/').some((n) => n === '.' || n === '..') ||
        (entry.label.startsWith('SFTP') && !path.startsWith('/'))
      )
        return say('请检查路径，SFTP 需使用绝对路径。')
      update(storeDirectories({ ...draft, audio: { id: current.id, directory: path } }))
    } else {
      update(storeDirectories({ ...draft, audio: undefined }))
    }
  }
  if (!data.entries.length)
    return <p className="profile-sync-hint">单词发音 · 请先添加文件服务器</p>
  return (
    <details>
      <summary>
        <Volume2 />
        单词发音 ·{' '}
        {data.audio
          ? data.entries.find((e) => e.id === data.audio?.id)?.label || '未配置'
          : '未开启'}
      </summary>
      <div className="profile-sync-content">
        {picked ? (
          <FolderPicker
            entry={picked}
            initial={audio?.directory || ''}
            choose={(v) => {
              if (v !== undefined) set({ ...draft, audio: { id: picker, directory: v } })
              browse('')
            }}
          />
        ) : (
          <>
            <p className="profile-sync-hint profile-sync-confirm">
              请选择包含 metadata.jsonl 和 audio 的 wiktionary-ipa-audio-en
              根目录，也可粘贴路径。
            </p>
            <label>
              <input
                type="radio"
                checked={!draft.audio}
                onChange={() => set({ ...draft, audio: undefined })}
              />{' '}
              关闭单词发音
            </label>
            {draft.entries.map((e) => (
              <div key={e.id}>
                <label>
                  <input
                    type="radio"
                    checked={audio?.id === e.id}
                    onChange={() =>
                      set({
                        ...draft,
                        audio: { id: e.id, directory: draft.audio?.directory || '' },
                      })
                    }
                  />{' '}
                  {e.label}
                </label>
                {audio?.id === e.id && (
                  <div className="profile-sync-row">
                    <label className="profile-sync-field">
                      发音目录
                      <input
                        placeholder="例如 /wiktionary-ipa-audio-en"
                        value={draft.audio?.directory ?? ''}
                        onChange={(ev) =>
                          set({
                            ...draft,
                            audio: { id: e.id, directory: ev.target.value },
                          })
                        }
                      />
                    </label>
                    <button onClick={() => browse(e.id)}>浏览</button>
                  </div>
                )}
              </div>
            ))}
            <small>
              发音来源独立于实时同步和定时备份，必须选择服务器和目录，默认未配置时不播放。
            </small>
            {note && <span role="alert">{note}</span>}
            <div className="profile-sync-row">
              <button className="primary" onClick={save}>
                保存设置
              </button>
            </div>
          </>
        )}
      </div>
    </details>
  )
}
