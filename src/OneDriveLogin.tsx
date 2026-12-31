import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'

type Challenge = { userCode: string; ticket: number[]; interval: number; expiresIn: number }
type Poll = { status: 'pending' | 'slow_down' | 'ready'; sealed?: number[] }

export function OneDriveLogin({ onReady }: { onReady: (value: number[] | null) => void }) {
  const [phase, setPhase] = useState<'idle' | 'start' | 'waiting' | 'ready' | 'error'>('idle')
  const [code, setCode] = useState('')
  const [error, setError] = useState('')
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    if (!attempt) return
    let cancelled = false
    let timer: ReturnType<typeof setTimeout>
    async function authorize() {
      try {
        const c = await invoke<Challenge>('onedrive_start')
        if (cancelled) return
        setCode(c.userCode)
        setPhase('waiting')
        const end = Date.now() + c.expiresIn * 1000
        let interval = c.interval * 1000
        while (Date.now() < end) {
          await new Promise<void>((resolve) => {
            timer = setTimeout(resolve, interval)
          })
          if (cancelled || Date.now() >= end) break
          const r = await invoke<Poll>('onedrive_poll', { ticket: c.ticket })
          if (cancelled) return
          if (r.status === 'ready' && r.sealed) {
            onReady(r.sealed)
            setError('')
            setPhase('ready')
            return
          }
          if (r.status === 'slow_down') interval += 5000
        }
        throw 'expired'
      } catch (e) {
        if (cancelled) return
        setPhase('error')
        setError(
          e === 'onedrive_config'
            ? '此版本未配置有效的 OneDrive 应用 ID 或权限。'
            : e === 'onedrive_folder'
              ? '请先启用个人 OneDrive 并允许访问应用文件夹。'
              : '登录未完成或验证码已过期，请重试。',
        )
      }
    }
    void authorize()
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  }, [attempt, onReady])
  return (
    <>
      <small>使用个人 Microsoft 账号。可用范围为 OneDrive 中的单词簿应用文件夹。</small>
      {(phase === 'idle' || phase === 'error') && (
        <button
          type="button"
          onClick={() => {
            setError('')
            setPhase('start')
            setAttempt((n) => n + 1)
          }}
        >
          登录 Microsoft 账号
        </button>
      )}
      {phase === 'start' && <small role="status">正在获取登录码…</small>}
      {phase === 'waiting' && (
        <>
          <label className="profile-sync-field">
            在微软登录页输入此代码
            <input
              readOnly
              value={code}
              onClick={(e) => e.currentTarget.select()}
              onFocus={(e) => e.currentTarget.select()}
            />
          </label>
          <button
            type="button"
            onClick={() =>
              void invoke('onedrive_browser').catch(() =>
                setError('请手动打开 https://microsoft.com/devicelogin'),
              )
            }
          >
            打开微软登录页
          </button>
          <small>等待授权中，请勿向他人提供登录码。</small>
        </>
      )}
      {phase === 'ready' && <small role="status">已授权，请保存服务器。</small>}
      {error && <small role="alert">{error}</small>}
    </>
  )
}
