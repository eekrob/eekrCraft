import { Maximize, Minimize, Minus, Square, SquareStack, X } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { desktop } from './desktop'
import type { WindowAction, WindowStatus } from './desktop'
import './window.css'

export function WindowChrome({ beforeClose }: { beforeClose?: () => Promise<void> }) {
  const [status, setStatus] = useState<WindowStatus>({ maximized: false, fullscreen: false })
  const [error, setError] = useState('')

  const run = useCallback((action: WindowAction) => {
    setError('')
    const pending = action === 'close' ? beforeClose?.() : undefined
    void Promise.resolve(pending)
      .then(() => desktop.windowAction(action))
      .then(setStatus)
      .catch((reason: unknown) => setError(String(reason)))
  }, [beforeClose])

  useEffect(() => {
    if (!desktop.available) return
    let active = true
    const update = (value: WindowStatus) => { if (active) setStatus(value) }
    const subscription = desktop.onWindowChanged(update)
    void subscription.then(() => desktop.windowStatus()).then(update).catch((reason: unknown) => {
      if (active) setError(String(reason))
    })
    return () => {
      active = false
      void subscription.then((unlisten) => unlisten()).catch(() => undefined)
    }
  }, [])

  useEffect(() => {
    if (!desktop.available) return
    const handleKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.repeat) return
      if (event.key === 'F11') {
        event.preventDefault()
        run('toggleFullscreen')
      } else if (event.key === 'Escape' && status.fullscreen) {
        event.preventDefault()
        run('exitFullscreen')
      }
    }
    window.addEventListener('keydown', handleKey)
    return () => window.removeEventListener('keydown', handleKey)
  }, [run, status.fullscreen])

  if (!desktop.available) return null

  const fullscreenLabel = status.fullscreen ? 'Выйти из полноэкранного режима' : 'Полноэкранный режим'
  const maximizeLabel = status.maximized ? 'Восстановить размер окна' : 'Развернуть окно'
  return (
    <div className="window-chrome" aria-label="Управление окном">
      <div className="window-chrome__drag" data-tauri-drag-region aria-hidden="true" />
      <div className="window-chrome__buttons">
        <button type="button" onClick={() => run('toggleFullscreen')} aria-label={fullscreenLabel}
          aria-pressed={status.fullscreen} title={fullscreenLabel + ' (F11)'}>
          {status.fullscreen ? <Minimize size={14} /> : <Maximize size={14} />}
        </button>
        <button type="button" onClick={() => run('minimize')} aria-label="Свернуть окно" title="Свернуть окно">
          <Minus size={15} />
        </button>
        <button type="button" onClick={() => run('toggleMaximize')} aria-label={maximizeLabel}
          title={maximizeLabel} disabled={status.fullscreen}>
          {status.maximized ? <SquareStack size={14} /> : <Square size={13} />}
        </button>
        <button className="window-chrome__close" type="button" onClick={() => run('close')}
          aria-label="Закрыть окно" title="Закрыть окно">
          <X size={15} />
        </button>
      </div>
      {error && <p className="window-chrome__error" role="alert">{error}</p>}
    </div>
  )
}
