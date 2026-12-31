import { useCallback, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { desktopCall } from './apiClient'
import { deviceDirectories, serverCredentials } from './DeviceSync'

export type PronunciationTarget = { bookId: string; wordId: string }

let audio: HTMLAudioElement | undefined
let objectUrl: string | undefined
let generation = 0
let lastOwner = ''

function releaseAudio() {
  const current = audio
  audio = undefined
  if (current) {
    current.onended = null
    current.onerror = null
    current.pause()
    current.src = ''
  }
  if (objectUrl) {
    URL.revokeObjectURL(objectUrl)
    objectUrl = undefined
  }
}

export function stopPronunciation() {
  generation++
  releaseAudio()
}

function stopRemotePronunciation() {
  const owner = lastOwner
  lastOwner = ''
  if (owner) void desktopCall('stop_pronunciation', { owner }).catch(() => {})
}

export async function playPronunciation(bookId: string, wordId: string) {
  stopPronunciation()
  if (!bookId || !wordId) return
  const data = deviceDirectories()
  const choice = data.audio
  const entry = choice && data.entries.find((e) => e.id === choice.id)
  const directory = choice?.directory.trim()
  if (!choice || !entry || !directory) return
  const mine = ++generation
  const owner = crypto.randomUUID()
  lastOwner = owner
  let clip: ArrayBuffer
  try {
    // A failed refresh must not prevent offline reads of verified cache entries.
    const sealed = await serverCredentials(entry).catch(() => entry.sealed)
    if (mine !== generation) return
    clip = await invoke<ArrayBuffer>('pronunciation_clip', {
      bookId,
      wordId,
      sealed,
      directory,
      owner,
    })
  } catch {
    return
  }
  if (mine !== generation || !clip || clip.byteLength === 0) return
  const url = URL.createObjectURL(new Blob([clip], { type: 'audio/mpeg' }))
  if (mine !== generation) {
    URL.revokeObjectURL(url)
    return
  }
  const player = new Audio(url)
  audio = player
  objectUrl = url
  player.onended = () => {
    if (audio === player) releaseAudio()
  }
  player.onerror = () => {
    if (audio === player) releaseAudio()
  }
  try {
    await player.play()
  } catch {
    if (audio === player) releaseAudio()
  }
}

export function usePronunciation(target?: PronunciationTarget | null, turn?: number) {
  const bookId = target?.bookId ?? ''
  const wordId = target?.wordId ?? ''
  useEffect(() => {
    if (!bookId || !wordId) {
      stopPronunciation()
      stopRemotePronunciation()
      return
    }
    void playPronunciation(bookId, wordId)
    return () => stopPronunciation()
  }, [bookId, wordId, turn])
  useEffect(
    () => () => {
      stopPronunciation()
      stopRemotePronunciation()
    },
    [],
  )
  return useCallback(() => {
    if (bookId && wordId) void playPronunciation(bookId, wordId)
  }, [bookId, wordId])
}
