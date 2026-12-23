import { useEffect, useState } from 'react'
import { FolderOpen, Database } from 'lucide-react'
import { db, dataDirectory, pickDataDirectory, changeDataDirectory } from './apiClient'

export function DataDirectorySettings({ onBusy }: { onBusy: (busy: boolean) => void }) {
  const [current, setCurrent] = useState('')
  const [directory, setDirectory] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [confirmExisting, setConfirmExisting] = useState(false)

  useEffect(() => {
    dataDirectory()
      .then((path) => {
        setCurrent(path)
        setDirectory(path)
      })
      .catch((e) => setError(String(e)))
  }, [])

  function loading(value: boolean) {
    setBusy(value)
    onBusy(value)
  }

  async function browse() {
    setConfirmExisting(false)
    loading(true)
    setError('')
    try {
      const selected = await pickDataDirectory()
      if (selected) setDirectory(selected)
    } catch (e) {
      setError(String(e))
    } finally {
      loading(false)
    }
  }

  async function apply(existing: boolean) {
    setConfirmExisting(false)
    loading(true)
    setError('')
    try {
      await db.flush()
      if (db.error) throw new Error('当前数据尚未保存，请先解决保存失败。')
      await changeDataDirectory(directory.trim(), existing)
      window.location.reload()
    } catch (e) {
      setError(String(e))
      loading(false)
    }
  }

  const changed = !!current && !!directory.trim() && current !== directory.trim()
  return (
    <section className="data-location">
      <h3>
        <Database /> 学习数据目录
      </h3>
      <p className="data-path">
        当前目录 <span>{current || '读取中…'}</span>
      </p>
      <label className="directory-picker">
        <input
          aria-label="学习数据目录"
          value={directory}
          disabled={busy || !current}
          onChange={(e) => {
            setDirectory(e.target.value)
            setConfirmExisting(false)
          }}
        />
        <button disabled={busy || !current} onClick={browse}>
          <FolderOpen />
          选择文件夹
        </button>
      </label>
      <div className="directory-actions">
        <button className="add" disabled={!changed || busy} onClick={() => apply(false)}>
          迁移当前数据
        </button>
        <button disabled={!changed || busy} onClick={() => setConfirmExisting(true)}>
          打开已有数据
        </button>
      </div>
      {confirmExisting && (
        <div className="directory-confirm">
          <p>
            将使用所选目录的学习记录，当前目录仍会保留。旧版数据库会先备份再升级，升级后不能用旧版写入。试用时请打开旧数据的副本。
          </p>
          <div className="directory-actions">
            <button className="primary" disabled={busy} onClick={() => apply(true)}>
              确认打开
            </button>
            <button onClick={() => setConfirmExisting(false)}>取消</button>
          </div>
        </div>
      )}
      <small>
        迁移会复制完整学习记录并保留原目录。也可打开旧版便携版的 data 文件夹。切换后应用会重新加载。
      </small>
      {busy && <p role="status">正在处理，请稍候…</p>}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </section>
  )
}
