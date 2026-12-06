import { Channel } from '@tauri-apps/api/core'
import { Download, ExternalLink, RotateCw } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { command, desktop } from './desktop'
import type { Settings } from './onboarding'
import { errorMessage } from './useWorkspace'

type Version = { version: string; openedAt: number }
type Overview = { version: string; history: Version[]; upgraded: boolean }
type Candidate = { version: string; notes: string | null; date: string | null; bytes: number | null }
type Progress = { phase: 'download' | 'verify'; downloaded: number; total: number | null }

export const beforeLauncherClose = () => command<void>('install_deferred_update')

export function useUpdateCenter(settings: Settings) {
  const [inventory, setInventory] = useState<Overview | null>(null)
  const [seen, setSeen] = useState(false)
  const [offered, setOffered] = useState<{ channel: Settings['updateChannel']; release: Candidate | null } | null>(null)
  const [progress, setProgress] = useState<Progress | null>(null)
  const [downloadedRelease, setDownloadedRelease] = useState<string | null>(null)
  const [deferredRelease, setDeferredRelease] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [note, setNote] = useState('')
  const [error, setError] = useState('')
  const current = useRef(settings.updateChannel)
  const working = useRef(false)
  current.current = settings.updateChannel
  const candidate = offered?.channel === settings.updateChannel ? offered.release : null
  const downloaded = candidate !== null && downloadedRelease === candidate.version
  const installOnClose = downloaded && deferredRelease === candidate.version
  const check = useCallback(async (background = false) => {
    if (!desktop.available || working.current) return
    const channel = current.current
    working.current = true
    setBusy(true)
    if (!background) { setNote(''); setError('') }
    try {
      const release = await command<Candidate | null>('check_update', { channel })
      if (current.current !== channel) return
      setOffered({ channel, release })
      if (!release && !background) setNote('Для этого канала новых версий нет.')
    } catch (failure) {
      if (!background && current.current === channel) setError(errorMessage(failure))
    } finally {
      setBusy(false)
      working.current = false
    }
  }, [])
  useEffect(() => {
    if (!desktop.available) return
    void command<Overview>('update_overview').then((overview) => {
      setInventory((previous) => previous?.upgraded ? previous : overview)
    }, () => undefined)
  }, [])
  useEffect(() => {
    if (!settings.integrations.updates) return
    const timer = window.setTimeout(() => { void check(true) }, 800)
    const schedule = window.setInterval(() => { void check(true) }, settings.updateIntervalMinutes * 60 * 1000)
    return () => { window.clearTimeout(timer); window.clearInterval(schedule) }
  }, [check, settings.integrations.updates, settings.updateChannel, settings.updateIntervalMinutes])
  const download = async () => {
    if (!candidate || working.current) return
    working.current = true
    setBusy(true)
    setError('')
    setProgress({ phase: 'download', downloaded: 0, total: null })
    try {
      await command<void>('download_update', { version: candidate.version, progress: new Channel<Progress>(setProgress) })
      setDownloadedRelease(candidate.version)
      setNote('Подпись проверена. Обновление готово к установке.')
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setProgress(null)
      setBusy(false)
      working.current = false
    }
  }
  const install = async () => {
    if (!candidate || working.current) return
    working.current = true
    setBusy(true)
    setError('')
    setNote('Запускаем установку и перезапуск…')
    try {
      await command<void>('install_update', { version: candidate.version })
    } catch (failure) {
      setError(errorMessage(failure))
      setNote('')
    } finally {
      setBusy(false)
      working.current = false
    }
  }
  const openReleases = () => { void command<void>('open_releases').catch((failure: unknown) => setError(errorMessage(failure))) }
  const defer = async (onClose: boolean) => {
    if (!candidate || !downloaded) return
    try {
      await command<void>('defer_update_install', { version: candidate.version, onClose })
      setDeferredRelease(onClose ? candidate.version : null)
      setNote(onClose ? 'Установка запланирована на закрытие окна.' : 'Обновление можно установить из этого окна позже.')
    } catch (failure) {
      setError(errorMessage(failure))
    }
  }
  return { inventory, seen, acknowledge: () => setSeen(true), candidate, progress, downloaded, busy, note, error,
    check, download, install, openReleases, installOnClose, defer }
}

export type UpdateCenter = ReturnType<typeof useUpdateCenter>

export function UpdatePanel({ settings, update, center, playing }: {
  settings: Settings; update: (patch: Partial<Settings>) => void; center: UpdateCenter; playing?: boolean
}) {
  const { inventory, candidate, progress, downloaded, busy } = center
  return <section className="game-panel">
    <div className="shell-inline">
      <label className="control-field"><span>Канал обновлений</span>
        <select value={settings.updateChannel} disabled={busy} onChange={(option) => update({ updateChannel: option.target.value as Settings['updateChannel'] })}>
          <option value="stable">Stable</option><option value="beta">Beta</option><option value="nightly">Nightly</option>
        </select>
      </label>
      <span>{inventory ? `Установлена ${inventory.version}` : 'eekrCraft'}</span>
    </div>
    <label className="control-field"><span>Частота автоматической проверки</span>
      <select value={settings.updateIntervalMinutes} onChange={(option) => update({ updateIntervalMinutes: Number(option.target.value) })}>
        <option value={15}>Каждые 15 минут</option><option value={60}>Раз в час</option>
        <option value={360}>Раз в шесть часов</option><option value={1440}>Раз в сутки</option>
      </select>
    </label>
    {settings.updateChannel === 'nightly' && <p className="shell-note">Nightly содержит экспериментальные сборки.</p>}
    <div className="shell-inline">
      <button className="shell-button" type="button" disabled={busy || !desktop.available} onClick={() => void center.check()}><RotateCw size={16} /> Проверить обновления</button>
      <button className="shell-button" type="button" disabled={!desktop.available} onClick={center.openReleases}><ExternalLink size={16} /> GitHub Releases</button>
    </div>
    {candidate && <div>
      <h3>Доступна версия {candidate.version}</h3>
      <p>{candidate.date ?? ''}{candidate.bytes ? ` · ${(candidate.bytes / 1024 ** 2).toFixed(1)} МБ` : ''}</p>
      {candidate.notes && <pre className="update-notes">{candidate.notes}</pre>}
      <div className="shell-inline">
        {!downloaded ? <button className="shell-button shell-button--primary" type="button" disabled={busy}
          onClick={() => void center.download()}><Download size={16} /> Скачать обновление</button>
          : <button className="shell-button shell-button--primary" type="button" disabled={busy || playing}
            onClick={() => void center.install()}>Установить и перезапустить</button>}
        {downloaded && <button className="shell-button" type="button" disabled={busy || playing}
          onClick={() => void center.defer(!center.installOnClose)}>
          {center.installOnClose ? 'Отменить установку при закрытии' : 'Установить при закрытии'}
        </button>}
      </div>
      {playing && downloaded && <p>Установка станет доступна после выхода из Minecraft.</p>}
    </div>}
    {progress && <div className="game-progress" role="status">
      <strong>{progress.phase === 'download' ? 'Загружаем обновление…' : 'Проверяем цифровую подпись…'}</strong>
      <progress max={progress.total ?? undefined} value={progress.total ? progress.downloaded : undefined} aria-label="Ход загрузки" />
    </div>}
    {center.note && <p role="status">{center.note}</p>}
    {center.error && <p role="alert">{center.error}</p>}
    {!!inventory?.history.length && <details>
      <summary>История версий</summary>
      <ul>{inventory.history.map((entry) => <li key={entry.openedAt + entry.version}>
        {entry.version} · {new Intl.DateTimeFormat('ru', { dateStyle: 'medium' }).format(entry.openedAt * 1000)}
      </li>)}</ul>
    </details>}
  </section>
}
