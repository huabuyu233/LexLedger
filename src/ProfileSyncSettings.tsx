import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react'
import { ArrowLeftRight, CloudUpload, Users } from 'lucide-react'
import { desktopCall } from './apiClient'
import './profile-sync.css'
import { AudioChoice, CloudChoices } from './CloudChoices'
import {
  saveServer,
  saveSealedServer,
  storeDirectories,
  deviceDirectories,
  type SyncRequest,
} from './DeviceSync'
import { OneDriveLogin } from './OneDriveLogin'

type Profile = { id: string; name: string }
type ProfileList = { active: string; profiles: Profile[] }
type Connection = {
  type: 'webdav' | 'sftp' | 'jianguoyun' | 'onedrive'
  davUrl: string
  davUser: string
  host: string
  port: string
  directory: string
  sshUser: string
  fingerprint: string
}

const emptyConnection: Connection = {
  type: 'webdav',
  davUrl: '',
  davUser: '',
  host: '',
  port: '22',
  directory: '',
  sshUser: '',
  fingerprint: '',
}
const uuid = /^[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}$/i
const connectionKey = 'lexledger.sync.connection'

// Read old form hints for migration. New connections are only stored via DPAPI.
function readConnection(id: string): Connection {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(connectionKey) ||
        localStorage.getItem(`lexledger.sync.connection.${id}`) ||
        '{}',
    )
    if (!saved || typeof saved !== 'object') return { ...emptyConnection }
    const s = saved as Record<string, unknown>
    const field = (key: string, fallback = '') =>
      typeof s[key] === 'string' ? (s[key] as string) : fallback
    return {
      ...emptyConnection,
      type: s.type === 'sftp' ? 'sftp' : 'webdav',
      davUser: field('davUser'),
      host: field('host'),
      port: field('port', '22'),
      directory: field('directory'),
      sshUser: field('sshUser'),
      fingerprint: field('fingerprint'),
    }
  } catch {
    return { ...emptyConnection }
  }
}

class InputError extends Error {}

// Only show known messages from the service. Never display a raw exception
// from a bridge or a connection, since it may contain the request.
function operationError(error: unknown): string {
  if (error instanceof InputError) return error.message
  const message = error instanceof Error ? error.message : ''
  const safeMessages = [
    '用户编号无效或已存在',
    '找不到用户数据库',
    '请使用文件数据库和 1 至 64 字的用户名称',
    '请先结束背诵再同步',
    '同步编号与当前用户不符',
    '请检查服务器地址、账号、目录及认证选项',
    '同步服务器连接或文件操作失败',
    'WebDAV 认证失败或没有目录权限',
    '远程目录不存在或有其他设备正在同步，请检查后重试',
    'HTTP 明文传输账号和学习数据，请明确确认后再使用',
    '无法建立 SSH 连接，请核对地址和服务器主机密钥指纹',
    '无法读取 SSH 私钥，请核对私钥及其口令',
    'SFTP 认证失败',
    '同步超时，请重试',
    '本次同步包过大',
    '远端数据缺失、损坏或版本不兼容，本次未合并',
    '当前用户数据已被其他窗口修改，请重新打开后同步',
    'SFTP 发布失败，请检查目录权限或稍后重新同步',
  ]
  const known = safeMessages.find((m) => message.includes(m))
  if (known) return known
  if (message.includes('两端同时修改了')) return '两端存在冲突，已保留各自数据，请核对后重试。'
  const status = message.match(/WebDAV 返回 HTTP \d{3}/)
  if (status) return status[0]
  return '操作失败，请检查设置后重试。'
}

function davAddress(value: string): URL {
  const input = value.trim()
  if (!input || /\s/.test(input)) throw new InputError('请输入有效的 WebDAV 服务器目录地址。')
  let url: URL
  try {
    url = new URL(input.includes('://') ? input : `https://${input}`)
  } catch {
    throw new InputError('请输入有效的 WebDAV 服务器目录地址。')
  }
  if (
    !['https:', 'http:'].includes(url.protocol) ||
    !url.hostname ||
    url.username ||
    url.password ||
    url.search ||
    url.hash
  ) {
    throw new InputError('地址须使用 HTTPS 或 HTTP，且不能包含账号、密码、查询参数或片段。')
  }
  return url
}

export function ProfileSyncSettings({
  onBusy,
  onSync,
}: {
  onBusy: (value: boolean) => void
  onSync: (request: SyncRequest) => void
}) {
  const [directories, setDirectories] = useState(deviceDirectories)
  const [syncName, setSyncName] = useState('')
  const [editing, setEditing] = useState<string | null>(null)
  const [list, setList] = useState<ProfileList | null>(null)
  const [selected, setSelected] = useState('')
  const [confirmSwitch, setConfirmSwitch] = useState(false)
  const [name, setName] = useState('')
  const [pairId, setPairId] = useState('')
  const [connection, setConnection] = useState<Connection>({ ...emptyConnection })
  const [sshHosts, setSshHosts] = useState<string[]>([])
  const [sshAlias, setSshAlias] = useState('')
  const useSshConfig = connection.type === 'sftp' && !!sshAlias
  const [allowHttp, setAllowHttp] = useState(false)
  const [auth, setAuth] = useState<'password' | 'key'>('password')
  const [keySource, setKeySource] = useState<'text' | 'file'>('text')
  const [password, setPassword] = useState('')
  const [drive, setDrive] = useState<number[] | null>(null)
  const [privateKey, setPrivateKey] = useState('')
  const [keyName, setKeyName] = useState('')
  const [passphrase, setPassphrase] = useState('')
  const [busy, setBusy] = useState(false)
  const busyRef = useRef(false)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState('')
  const [loadKey, setLoadKey] = useState(0)

  useEffect(() => {
    let live = true
    desktopCall<{ hosts: string[] }>('list_ssh_hosts')
      .then(({ hosts }) => {
        if (live) setSshHosts(hosts)
      })
      .catch(() => {
        if (live) setSshHosts([])
      })
    desktopCall<ProfileList>('list_profiles')
      .then((data) => {
        if (!live) return
        setList(data)
        setSelected(data.active)
        setConnection(readConnection(data.active))
      })
      .catch((e: unknown) => {
        if (live) setError(operationError(e))
      })
    return () => {
      live = false
    }
  }, [loadKey])

  useEffect(
    () => () => {
      if (busyRef.current) onBusy(false)
    },
    [onBusy],
  )

  const clearSecrets = useCallback(() => {
    setDrive(null)
    setPassword('')
    setPrivateKey('')
    setKeyName('')
    setPassphrase('')
  }, [])

  async function run(work: () => Promise<void>): Promise<boolean> {
    if (busyRef.current) return false
    busyRef.current = true
    setBusy(true)
    onBusy(true)
    setError('')
    setNotice('')
    try {
      await work()
      return true
    } catch (e) {
      setError(operationError(e))
      return false
    } finally {
      busyRef.current = false
      setBusy(false)
      onBusy(false)
    }
  }

  function update<K extends keyof Connection>(key: K, value: Connection[K]) {
    setConnection((old) => ({ ...old, [key]: value }))
    if (key === 'davUrl') setAllowHttp(false)
  }

  async function createProfile(event: FormEvent) {
    event.preventDefault()
    await run(async () => {
      const trimmedName = name.trim()
      const id = pairId.trim().toLowerCase()
      if (!trimmedName || trimmedName.length > 64)
        throw new InputError('请输入 1 至 64 字的档案名称。')
      if (id && !uuid.test(id)) throw new InputError('请输入源设备显示的完整档案编号。')
      const created = await desktopCall<Profile>('create_profile', {
        name: trimmedName,
        ...(id ? { profileId: id } : {}),
      })
      setList((old) => old && { ...old, profiles: [...old.profiles, created] })
      setSelected(created.id)
      setConfirmSwitch(false)
      setName('')
      setPairId('')
      setNotice('档案已创建。选择并切换后即可同步。')
    })
  }

  async function switchProfile() {
    const ok = await run(async () => {
      await desktopCall('select_profile', { profileId: selected })
      clearSecrets()
    })
    if (ok) window.location.reload()
  }

  async function readKeyFile(file: File | undefined) {
    if (!file) return
    await run(async () => {
      setPrivateKey('')
      setKeyName('')
      if (file.size > 256 * 1024) throw new InputError('私钥文件过大，请选择有效的 SSH 私钥文件。')
      const content = await file.text()
      if (!content.trim()) throw new InputError('私钥文件为空。')
      setPrivateKey(content)
      setKeyName(file.name)
    })
  }

  async function sync(event: FormEvent) {
    event.preventDefault()
    if (!list) return
    await run(async () => {
      let target: object
      const c = connection
      if (c.type === 'onedrive') {
        if (!drive) throw new InputError('请先登录 Microsoft 账号。')
        target = drive
      } else if (c.type === 'jianguoyun') {
        if (!c.davUser.trim() || c.davUser.includes(':') || !password.trim())
          throw new InputError('请填写坚果云账号和应用密码。')
        target = { type: 'jianguoyun', username: c.davUser.trim(), password: password.trim() }
      } else if (c.type === 'webdav') {
        const url = davAddress(c.davUrl)
        if (url.protocol === 'http:' && !allowHttp)
          throw new InputError('HTTP 会明文传输账号和数据，请先明确勾选确认。')
        if (!c.davUser.trim() || c.davUser.includes(':') || !password)
          throw new InputError('请输入 WebDAV 账号和密码。')
        target = { type: 'webdav', url: url.href, username: c.davUser.trim(), password, allowHttp }
      } else if (useSshConfig) {
        target = { type: 'openssh', alias: sshAlias, directory: '/' }
      } else {
        const host = c.host.trim()
        const port = Number(c.port)
        const fingerprint = c.fingerprint.trim()
        if (
          !host ||
          /[\s/@?#]/.test(host) ||
          host.includes('://') ||
          !Number.isInteger(port) ||
          port < 1 ||
          port > 65535 ||
          !c.sshUser.trim() ||
          !/^SHA256:[A-Za-z0-9+/]{43}$/.test(fingerprint)
        ) {
          throw new InputError('请检查主机、端口、目录、账号和 SHA256 主机指纹。')
        }
        if (auth === 'password' && !password) throw new InputError('请输入 SFTP 密码。')
        if (auth === 'key' && !privateKey.trim())
          throw new InputError('请粘贴私钥正文或选择私钥文件。')
        target = {
          type: 'sftp',
          host,
          port,
          directory: '/',
          username: c.sshUser.trim(),
          hostKeySha256: fingerprint,
          ...(auth === 'password'
            ? { password }
            : { privateKey, ...(passphrase ? { passphrase } : {}) }),
        }
      }
      const label = syncName.trim()
      if (
        !label ||
        directories.entries.some(
          (e) =>
            e.id !== editing &&
            e.label.split(' · ').slice(1).join(' · ').toLowerCase() === label.toLowerCase(),
        )
      )
        throw new InputError('请填写不重复的服务器名称。')
      setDirectories(
        c.type === 'onedrive' && drive
          ? saveSealedServer(label, drive, 'OneDrive', editing || undefined)
          : await saveServer(
              label,
              target,
              c.type === 'webdav' ? 'WebDAV' : c.type === 'jianguoyun' ? '坚果云' : 'SFTP',
              editing || undefined,
            ),
      )
      clearSecrets()
      setEditing(null)
      setSyncName('')
      setNotice('已保存服务器。请在实时同步、定时备份或单词发音中分别选择。')
    })
  }

  let isHttp = false
  try {
    isHttp = davAddress(connection.davUrl).protocol === 'http:'
  } catch {
    /* Incomplete address */
  }

  return (
    <section className="profile-sync-settings" aria-label="用户档案与同步" aria-busy={busy}>
      <h3>
        <Users /> 用户档案与同步
      </h3>
      <details open>
        <summary>
          <Users /> 用户档案
        </summary>
        <div className="profile-sync-content">
          {list ? (
            <>
              <p className="profile-sync-hint">
                当前档案 {list.profiles.find((p) => p.id === list.active)?.name || '未知'}
              </p>
              <label className="profile-sync-field">
                档案编号
                <input readOnly value={list.active} aria-label="当前档案编号，可选中复制" />
              </label>
              <div className="profile-sync-row">
                <label className="profile-sync-field">
                  选择档案
                  <select
                    value={selected}
                    disabled={busy}
                    onChange={(e) => {
                      setSelected(e.target.value)
                      setConfirmSwitch(false)
                    }}
                  >
                    {list.profiles.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                        {p.id === list.active ? '（当前）' : ''}
                      </option>
                    ))}
                  </select>
                </label>
                <button
                  type="button"
                  disabled={busy || selected === list.active}
                  onClick={() => setConfirmSwitch(true)}
                >
                  <ArrowLeftRight /> 切换
                </button>
              </div>
              {confirmSwitch && (
                <div className="profile-sync-confirm">
                  <p>切换后将重新加载应用，原档案数据会保留。</p>
                  <div className="profile-sync-row">
                    <button
                      type="button"
                      className="primary"
                      disabled={busy}
                      onClick={switchProfile}
                    >
                      确认切换
                    </button>
                    <button type="button" disabled={busy} onClick={() => setConfirmSwitch(false)}>
                      取消
                    </button>
                  </div>
                </div>
              )}
              <details>
                <summary>创建档案或配对其他设备</summary>
                <form className="profile-sync-content" onSubmit={createProfile}>
                  <fieldset disabled={busy}>
                    <label className="profile-sync-field">
                      档案名称
                      <input
                        value={name}
                        maxLength={64}
                        onChange={(e) => setName(e.target.value)}
                        required
                      />
                    </label>
                    <label className="profile-sync-field">
                      源设备档案编号（新建独立档案时留空）
                      <input
                        value={pairId}
                        onChange={(e) => setPairId(e.target.value)}
                        autoComplete="off"
                        spellCheck={false}
                      />
                    </label>
                    <button type="submit" className="add" disabled={busy || !name.trim()}>
                      创建档案
                    </button>
                  </fieldset>
                  <small>配对时填写源设备的编号，创建并切换后，在同一服务器目录手动同步。</small>
                </form>
              </details>
            </>
          ) : (
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setError('')
                setLoadKey((n) => n + 1)
              }}
            >
              重新读取档案
            </button>
          )}
        </div>
      </details>
      <details>
        <summary>
          <CloudUpload /> 文件服务器
        </summary>
        <div className="profile-sync-content">
          {directories.entries.map((e) => {
            const used =
              directories.active === e.id ||
              e.backupPath !== undefined ||
              directories.audio?.id === e.id
            return (
              <div className="profile-sync-row" key={e.id}>
                <span>
                  {e.label} {used ? '· 使用中' : ''}
                </span>
                <button
                  disabled={busy || used}
                  onClick={() => {
                    clearSecrets()
                    setEditing(e.id)
                    setSyncName(e.label.split(' · ').slice(1).join(' · '))
                    setConnection({
                      ...emptyConnection,
                      type: e.label.startsWith('SFTP')
                        ? 'sftp'
                        : e.label.startsWith('坚果云')
                          ? 'jianguoyun'
                          : e.label.startsWith('OneDrive')
                            ? 'onedrive'
                            : 'webdav',
                    })
                    setSshAlias('')
                  }}
                >
                  重新配置
                </button>
                <button
                  disabled={busy || used}
                  onClick={() => {
                    if (confirm('从本机移除 ' + e.label + '？')) {
                      setEditing(null)
                      setDirectories(
                        storeDirectories({
                          ...directories,
                          entries: directories.entries.filter((x) => x.id !== e.id),
                          ...(directories.audio?.id === e.id ? { audio: undefined } : {}),
                        }),
                      )
                    }
                  }}
                >
                  移除
                </button>
              </div>
            )
          })}
          {editing === null && (
            <button
              className="primary"
              onClick={() => {
                clearSecrets()
                setSyncName('')
                setConnection({ ...emptyConnection })
                setSshAlias('')
                setEditing('')
              }}
            >
              添加文件服务器
            </button>
          )}
        </div>
        {editing !== null && (
          <form className="profile-sync-content" onSubmit={sync} autoComplete="off">
            <fieldset disabled={busy || !list}>
              <label className="profile-sync-field">
                服务器名称（必填）
                <input
                  value={syncName}
                  maxLength={32}
                  onChange={(e) => setSyncName(e.target.value)}
                  placeholder="例如 家中 NAS"
                />
              </label>
              <label className="profile-sync-field">
                连接方式
                <select
                  value={connection.type}
                  onChange={(e) => {
                    update('type', e.target.value as Connection['type'])
                    update('davUser', '')
                    clearSecrets()
                    setAllowHttp(false)
                  }}
                >
                  <option value="jianguoyun">坚果云</option>
                  <option value="onedrive">OneDrive（个人）</option>
                  <option value="webdav">WebDAV</option>
                  <option value="sftp">SFTP</option>
                </select>
              </label>
              {connection.type === 'onedrive' ? (
                <OneDriveLogin onReady={setDrive} />
              ) : connection.type === 'jianguoyun' ? (
                <>
                  <label className="profile-sync-field">
                    坚果云账号
                    <input
                      value={connection.davUser}
                      onChange={(e) => update('davUser', e.target.value)}
                      placeholder="注册邮箱"
                      autoComplete="off"
                      required
                    />
                  </label>
                  <small>
                    登录坚果云官网，在「账户信息 → 安全选项 →
                    第三方应用管理」为单词簿生成应用密码。请勿填写登录密码。
                  </small>
                </>
              ) : connection.type === 'webdav' ? (
                <>
                  <label className="profile-sync-field">
                    WebDAV 服务根地址
                    <input
                      value={connection.davUrl}
                      onChange={(e) => update('davUrl', e.target.value)}
                      placeholder="https://dav.example.org/lexledger/"
                      spellCheck={false}
                      autoComplete="off"
                      required
                    />
                  </label>
                  <small>默认使用 HTTPS。两台设备请填写同一个专用目录。</small>
                  {isHttp && (
                    <label className="profile-sync-warning">
                      <input
                        type="checkbox"
                        checked={allowHttp}
                        onChange={(e) => setAllowHttp(e.target.checked)}
                      />
                      我了解 HTTP 会明文传输账号、密码和学习数据，仍要使用。
                    </label>
                  )}
                  <label className="profile-sync-field">
                    账号
                    <input
                      value={connection.davUser}
                      onChange={(e) => update('davUser', e.target.value)}
                      autoComplete="off"
                      required
                    />
                  </label>
                </>
              ) : (
                <>
                  <label className="profile-sync-field">
                    本机 SSH 配置
                    <select
                      value={sshAlias}
                      onChange={(e) => {
                        clearSecrets()
                        setSshAlias(e.target.value)
                      }}
                    >
                      <option value="">手动填写</option>
                      {sshHosts.map((alias) => (
                        <option key={alias} value={alias}>
                          {alias}
                        </option>
                      ))}
                    </select>
                  </label>
                  {useSshConfig ? (
                    <small>
                      使用本机 OpenSSH 的账号、端口和密钥。请确保此主机已受信任，且可免密登录。
                    </small>
                  ) : (
                    <>
                      {!sshHosts.length && (
                        <small>未在 ~/.ssh/config 中找到可选主机，可手动填写。</small>
                      )}
                      <div className="profile-sync-grid">
                        <label className="profile-sync-field">
                          主机
                          <input
                            value={connection.host}
                            onChange={(e) => update('host', e.target.value)}
                            placeholder="sftp.example.org"
                            autoComplete="off"
                            spellCheck={false}
                            required
                          />
                        </label>
                        <label className="profile-sync-field">
                          端口
                          <input
                            type="number"
                            min="1"
                            max="65535"
                            value={connection.port}
                            onChange={(e) => update('port', e.target.value)}
                            required
                          />
                        </label>
                      </div>
                    </>
                  )}
                  {!useSshConfig && (
                    <>
                      <label className="profile-sync-field">
                        账号
                        <input
                          value={connection.sshUser}
                          onChange={(e) => update('sshUser', e.target.value)}
                          autoComplete="off"
                          required
                        />
                      </label>
                      <label className="profile-sync-field">
                        服务器主机密钥指纹
                        <input
                          value={connection.fingerprint}
                          onChange={(e) => update('fingerprint', e.target.value)}
                          placeholder="SHA256:…"
                          autoComplete="off"
                          spellCheck={false}
                          required
                        />
                      </label>
                      <small>请通过可信渠道核对服务器的 SHA256 指纹。</small>
                      <label className="profile-sync-field">
                        认证方式
                        <select
                          value={auth}
                          onChange={(e) => {
                            setAuth(e.target.value as 'password' | 'key')
                            clearSecrets()
                          }}
                        >
                          <option value="password">密码</option>
                          <option value="key">SSH 私钥</option>
                        </select>
                      </label>
                    </>
                  )}
                </>
              )}
              {useSshConfig || connection.type === 'onedrive' ? null : connection.type !== 'sftp' ||
                auth === 'password' ? (
                <label className="profile-sync-field">
                  {connection.type === 'jianguoyun' ? '坚果云应用密码' : '密码或应用密码'}
                  <input
                    type="password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    autoComplete="off"
                    required
                  />
                </label>
              ) : (
                <>
                  <label className="profile-sync-field">
                    私钥来源
                    <select
                      value={keySource}
                      onChange={(e) => {
                        setKeySource(e.target.value as 'text' | 'file')
                        clearSecrets()
                      }}
                    >
                      <option value="text">粘贴正文</option>
                      <option value="file">选择文件</option>
                    </select>
                  </label>
                  {keySource === 'text' ? (
                    <label className="profile-sync-field">
                      私钥正文
                      <textarea
                        value={privateKey}
                        onChange={(e) => setPrivateKey(e.target.value)}
                        rows={4}
                        spellCheck={false}
                        autoComplete="off"
                        required
                      />
                    </label>
                  ) : (
                    <label className="profile-sync-field">
                      选择私钥文件
                      <input
                        type="file"
                        onChange={(e) => {
                          const file = e.target.files?.[0]
                          e.target.value = ''
                          void readKeyFile(file)
                        }}
                      />
                      {keyName && <small>已选择 {keyName}</small>}
                    </label>
                  )}
                  <label className="profile-sync-field">
                    私钥口令（如有）
                    <input
                      type="password"
                      value={passphrase}
                      onChange={(e) => setPassphrase(e.target.value)}
                      autoComplete="off"
                    />
                  </label>
                </>
              )}
              <small>凭据在本机加密保存，所有词书共用。服务器可读取同步与备份数据。</small>
              <div className="profile-sync-row">
                <button
                  type="button"
                  onClick={() => {
                    clearSecrets()
                    setEditing(null)
                  }}
                >
                  取消
                </button>
                <button
                  className="primary"
                  type="submit"
                  disabled={connection.type === 'onedrive' && !drive}
                >
                  保存服务器
                </button>
              </div>
            </fieldset>
          </form>
        )}
      </details>
      {[false, true].map((b) => (
        <CloudChoices
          key={String(b)}
          data={directories}
          update={setDirectories}
          backup={b}
          check={() => onSync({})}
        />
      ))}
      <AudioChoice data={directories} update={setDirectories} />
      {busy && <p role="status">正在处理，请稍候…</p>}
      {notice && <p role="status">{notice}</p>}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </section>
  )
}
