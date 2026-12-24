import { useCallback, useEffect, useRef, useState } from 'react'
import { ChevronLeft, ChevronRight, Eye, EyeOff, RotateCcw } from 'lucide-react'
import { desktopCall } from './apiClient'

type Brief = { word: string; wordId: string }
type Frame = {
  total: number
  index: number | null
  previous: Brief | null
  current: Brief | null
  next: Brief | null
  details: { meaning: string; note: string; phonetic: string; label: string } | null
}

export function QuickBrowse({ bookId, close }: { bookId: string; close: () => void }) {
  const [frame, setFrame] = useState<Frame>()
  const [error, setError] = useState('')
  const busy = useRef(false)
  const move = useCallback(
    async (action: 'previous' | 'next' | 'peek' | 'restart' | 'resume') => {
      if (busy.current) return
      busy.current = true
      try {
        const result = await desktopCall<Frame>('quick_browse', { bookId, action })
        setFrame(result)
        setError('')
      } catch (e) {
        setError(String(e))
      } finally {
        busy.current = false
      }
    },
    [bookId],
  )
  useEffect(() => {
    void move('resume')
  }, [move])
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.altKey || e.ctrlKey || e.metaKey || e.isComposing || e.repeat) return
      if (e.key === 'Escape') close()
      else if (e.key === 'ArrowLeft' && frame?.previous) void move('previous')
      else if (e.key === 'ArrowRight' && frame?.next) void move('next')
      else if (e.code === 'Space') void move(frame?.details ? 'resume' : 'peek')
      else return
      e.preventDefault()
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [close, frame, move])
  return (
    <>
      <section className="speed" aria-label="极速过词">
        {error ? (
          <div role="alert">
            {error}
            <button onClick={() => move('resume')}>重新读取</button>
          </div>
        ) : !frame ? (
          <p>正在读取断点…</p>
        ) : !frame.current ? (
          <p>本书没有可速刷的单词。</p>
        ) : (
          <>
            <div className="speed-progress">
              <b className="count-pop" key={frame.index ?? -1}>
                {(frame.index ?? 0) + 1}
              </b>{' '}
              / {frame.total}
              <progress max={frame.total} value={(frame.index ?? 0) + 1} />
            </div>
            <div className="speed-strip">
              <button
                aria-label="上一个单词"
                disabled={!frame.previous}
                onClick={() => move('previous')}
              >
                <ChevronLeft />
                <span>{frame.previous?.word}</span>
              </button>
              <strong aria-live="polite" key={frame.current.wordId}>
                {frame.current.word}
              </strong>
              <button aria-label="下一个单词" disabled={!frame.next} onClick={() => move('next')}>
                <span>{frame.next?.word}</span>
                <ChevronRight />
              </button>
            </div>
            <button
              aria-expanded={!!frame.details}
              className="peek"
              onClick={() => move(frame.details ? 'resume' : 'peek')}
            >
              <span className="peek-label" key={frame.details ? 'hide' : 'show'}>
                {frame.details ? (
                  <>
                    <EyeOff />
                    收起释义
                  </>
                ) : (
                  <>
                    <Eye />
                    偷看释义
                  </>
                )}
              </span>
              <kbd>空格</kbd>
            </button>
            <div className="speed-answer">
              {frame.details && (
                <>
                  <small>
                    {frame.details.label} {frame.details.phonetic}
                  </small>
                  <p>{frame.details.meaning || '暂无释义'}</p>
                  <small>{frame.details.note}</small>
                </>
              )}
            </div>
          </>
        )}
      </section>
      <footer>
        <span>← → 切换单词 · 自动保存位置，不计入打卡</span>
        <button className="right" disabled={!frame?.index} onClick={() => move('restart')}>
          <RotateCcw />
          从头开始
        </button>
      </footer>
    </>
  )
}
