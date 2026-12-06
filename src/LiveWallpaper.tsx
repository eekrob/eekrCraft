import { isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useEffect, useReducer, useRef, useState } from 'react'
import type { CSSProperties, Dispatch } from 'react'
import { useMedia } from './onboarding'
import type { Settings } from './onboarding'
import { themeWallpaper, wallpaperFiles } from './wallpaper'
import type { WallpaperPreferences } from './wallpaper'
import './live.css'

const fadeMs = 540
const playbackError = 'Не удалось воспроизвести видео. Для своего файла попробуйте MP4 с кодеком H.264 или WebM с VP8/VP9.'

type VideoFrame = { id: number; url: string }
type VideoStage = {
  id: number
  shown: VideoFrame | null
  pending: VideoFrame | null
  leaving: VideoFrame | null
  error: string
}

type VideoAction =
  | { type: 'request'; id: number }
  | { type: 'load'; frame: VideoFrame }
  | { type: 'reveal' | 'expire'; id: number }
  | { type: 'fail'; id: number; error: string }

const emptyStage: VideoStage = { id: 0, shown: null, pending: null, leaving: null, error: '' }

function updateStage(stage: VideoStage, action: VideoAction): VideoStage {
  switch (action.type) {
    case 'request':
      return { ...stage, id: action.id, pending: null, leaving: null, error: '' }
    case 'load':
      return stage.id === action.frame.id ? { ...stage, pending: action.frame } : stage
    case 'reveal':
      return stage.pending?.id === action.id
        ? { ...stage, shown: stage.pending, pending: null, leaving: stage.shown }
        : stage
    case 'expire':
      return stage.leaving?.id === action.id ? { ...stage, leaving: null } : stage
    case 'fail':
      if (stage.id === action.id) return { ...emptyStage, id: stage.id, error: action.error }
      if (stage.shown?.id === action.id) return { ...stage, shown: null }
      return stage
  }
}

function useWindowVisible() {
  const [documentVisible, setDocumentVisible] = useState(!document.hidden)
  const [windowVisible, setWindowVisible] = useState(true)

  useEffect(() => {
    const visibilityChanged = () => setDocumentVisible(!document.hidden)
    document.addEventListener('visibilitychange', visibilityChanged)
    let listening = true
    const subscription = isTauri() ? listen<boolean>('launcher-wallpaper-visibility', ({ payload }) => {
      if (listening) setWindowVisible(payload)
    }).catch(() => undefined) : undefined
    return () => {
      listening = false
      document.removeEventListener('visibilitychange', visibilityChanged)
      void subscription?.then((unlisten) => unlisten?.())
    }
  }, [])

  return windowVisible && documentVisible
}

function VideoLayer({ frame, phase, paused, wallpaper, dispatch }: {
  frame: VideoFrame
  phase: 'shown' | 'pending' | 'leaving'
  paused: boolean
  wallpaper: WallpaperPreferences
  dispatch: Dispatch<VideoAction>
}) {
  const video = useRef<HTMLVideoElement>(null)

  useEffect(() => {
    const element = video.current
    if (!element) return
    element.src = frame.url
    return () => {
      element.pause()
      element.removeAttribute('src')
      element.load()
    }
  }, [frame.url])

  useEffect(() => {
    const element = video.current
    if (!element) return
    element.playbackRate = wallpaper.speed / 100
  }, [wallpaper.speed])

  useEffect(() => {
    const element = video.current
    if (!element) return
    element.muted = phase !== 'shown' || !wallpaper.sound
    if (paused) {
      element.pause()
      return
    }
    let current = true
    const reportPlaybackError = () => dispatch({ type: 'fail', id: frame.id, error: playbackError })
    void element.play().catch((error: unknown) => {
      if (!current || (error instanceof DOMException && error.name === 'AbortError')) return
      if (error instanceof DOMException && error.name === 'NotAllowedError' && !element.muted) {
        element.muted = true
        void element.play().catch(() => { if (current) reportPlaybackError() })
      } else {
        reportPlaybackError()
      }
    })
    return () => { current = false }
  }, [dispatch, frame.id, paused, phase, wallpaper.sound])

  const reveal = () => dispatch({ type: 'reveal', id: frame.id })
  return <div
    className="live-wallpaper__frame"
    data-phase={phase}
    style={{ '--live-crossfade-time': fadeMs + 'ms' } as CSSProperties}
  >
    <video ref={video} preload="auto" loop playsInline disablePictureInPicture
      onLoadedData={reveal} onPlaying={reveal}
      onError={() => dispatch({ type: 'fail', id: frame.id, error: playbackError })} />
    <div className="live-wallpaper__shade" />
  </div>
}

export function LiveWallpaperVideo({ settings, preview = false }: { settings: Settings; preview?: boolean }) {
  const wallpaper = settings.wallpaper
  const darkSystem = useMedia('(prefers-color-scheme: dark)')
  const source = wallpaper.source === 'theme'
    ? themeWallpaper(settings.theme === 'system' ? darkSystem ? 'dark' : 'light' : settings.theme)
    : wallpaper.source
  const customFile = source === 'custom' ? wallpaper.custom?.file ?? null : null
  const [stage, dispatch] = useReducer(updateStage, emptyStage)
  const sequence = useRef(0)
  const visible = useWindowVisible()

  useEffect(() => {
    let current = true
    const id = ++sequence.current
    dispatch({ type: 'request', id })
    void wallpaperFiles.resolve(source, customFile).then(
      (url) => { if (current) dispatch({ type: 'load', frame: { id, url } }) },
      (error: unknown) => {
        if (current) dispatch({ type: 'fail', id, error: error instanceof Error ? error.message : String(error) })
      },
    )
    return () => { current = false }
  }, [source, customFile])

  useEffect(() => {
    if (!stage.leaving) return
    const { id } = stage.leaving
    const timer = window.setTimeout(() => dispatch({ type: 'expire', id }), fadeMs + 35)
    return () => window.clearTimeout(timer)
  }, [stage.leaving])

  useEffect(() => {
    if (!stage.pending || !visible) return
    const { id } = stage.pending
    const timer = window.setTimeout(() => dispatch({ type: 'fail', id, error: playbackError }), 12000)
    return () => window.clearTimeout(timer)
  }, [stage.pending, visible])

  const properties = {
    '--live-blur': wallpaper.blur + 'px',
    '--live-darken': wallpaper.darken / 100,
    '--live-brightness': wallpaper.brightness / 100,
    '--live-saturation': wallpaper.saturation / 100,
    '--live-opacity': wallpaper.opacity / 100,
    '--live-scale': wallpaper.scale / 100,
    '--live-overscan': wallpaper.blur * 2 + 'px',
  } as CSSProperties
  const frames = [stage.leaving, stage.shown, stage.pending].filter((frame) => frame !== null)

  return <div
    className={preview ? 'live-wallpaper live-wallpaper--preview' : 'live-wallpaper'}
    data-frame-ready={!!stage.shown || undefined}
    data-panels={wallpaper.transparentPanels || undefined}
    aria-hidden={preview ? undefined : true}
    style={properties}
  >
    {frames.map((frame) => <VideoLayer key={frame.id} frame={frame} paused={!visible}
      phase={frame === stage.shown ? 'shown' : frame === stage.pending ? 'pending' : 'leaving'}
      wallpaper={wallpaper} dispatch={dispatch} />)}
    {!preview && stage.shown && <span className="live-wallpaper__contrast" />}
    {preview && !stage.shown && <p className="live-wallpaper__status" role="status">{stage.error || 'Подготавливаем видео…'}</p>}
  </div>
}

export function LiveWallpaper({ settings, active }: { settings: Settings; active: boolean }) {
  return active && settings.wallpaper.enabled && !settings.wallpaper.economy && wallpaperFiles.supported
    ? <LiveWallpaperVideo settings={settings} />
    : null
}
