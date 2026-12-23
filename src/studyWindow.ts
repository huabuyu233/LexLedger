import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { db } from './apiClient'

export const rowHeight = 76
const headingHeight = 36
type Session = NonNullable<typeof db.session>

// Index the sequence, including inserted retries, without creating React rows.
function indexRows(s: Session, words: { unit: string }[]) {
  const offsets = [0]
  const headings = new Map<number, string>()
  const chapters = new Map<string, number>()
  let last = ''
  const add = ({ index, practice }: Session['queue'][number]) => {
    const unit = words[index].unit
    const pos = offsets.length - 1
    const heading = !('mode' in s && s.mode==='shuffled') && (!practice || !last) && unit !== last
    if (heading) {
      last = unit
      headings.set(pos, unit)
      if (!chapters.has(unit)) chapters.set(unit, pos)
    }
    offsets.push(offsets[pos] + rowHeight + (heading ? headingHeight : 0))
  }
  s.past.forEach(add)
  s.queue.forEach(add)
  return { offsets, headings, chapters }
}

function rowAt(offsets: number[], y: number) {
  let lo = 0,
    hi = offsets.length - 1
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2)
    if (offsets[mid] <= y) lo = mid
    else hi = mid - 1
  }
  return lo
}

export function useStudyWindow(animated: boolean, jump: { unit: string } | null) {
  const s = db.session!,
    book = db.book!
  const cursor = s.past.length,
    total = cursor + s.queue.length
  // Moving the head of the queue to past preserves layout. Inserting/removing rows changes total.
  const { offsets, headings, chapters } = useMemo(() => indexRows(s, book.words), [s, book, total])
  const stage = useRef<HTMLDivElement>(null)
  const [height, setHeight] = useState(0)
  const [top, setTop] = useState(0)
  const frame = useRef(0)
  const current = cursor < total ? offsets[cursor + 1] - rowHeight : offsets[total]
  const target = Math.max(0, Math.round(current + rowHeight / 2 - height * 0.6))
  const extent = offsets[total] + Math.max(rowHeight, Math.ceil(height * 0.4 + rowHeight / 2))
  const start = Math.max(0, rowAt(offsets, top) - 4)
  const end = Math.min(total, rowAt(offsets, top + height) + 5)
  const away = current < top - 1 || current + rowHeight > top + height + 1

  function stop() {
    cancelAnimationFrame(frame.current)
  }
  function move(to: number, smooth = animated) {
    const el = stage.current!
    stop()
    const from = el.scrollTop,
      delta = to - from
    if (!smooth || Math.abs(delta) > height || Math.abs(delta) < 2) {
      el.scrollTop = to
      setTop(el.scrollTop)
      return
    }
    const begin = performance.now()
    function step(time: number) {
      const t = Math.max(0, Math.min(1, (time - begin) / 215))
      el.scrollTop = from + delta * (1 - Math.pow(1 - t, 3))
      if (t < 1) frame.current = requestAnimationFrame(step)
    }
    frame.current = requestAnimationFrame(step)
  }
  useLayoutEffect(() => {
    const el = stage.current!
    const measure = () => setHeight(el.clientHeight)
    const observer = new ResizeObserver(measure)
    observer.observe(el)
    measure()
    return () => {
      observer.disconnect()
      stop()
    }
  }, [])
  useLayoutEffect(() => {
    if (height) move(target)
  }, [height, cursor, target, s.queue[0], animated])
  useLayoutEffect(() => {
    const pos = jump && chapters.get(jump.unit)
    if (pos != null) move(offsets[pos], false)
  }, [jump])
  return {
    stage,
    current,
    extent,
    start,
    end,
    headings,
    offsets,
    away,
    onScroll: () => setTop(stage.current!.scrollTop),
    stop,
    follow: (smooth = animated) => move(target, smooth),
  }
}
