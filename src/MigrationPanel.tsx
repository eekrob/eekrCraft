import { invoke } from '@tauri-apps/api/core'
import { FolderOpen, HardDrive, Import, Search } from 'lucide-react'
import { useState } from 'react'
import { Action } from './JourneyControls'
import { desktop } from './desktop'
import type { AppState } from './desktop'
import type { Loader } from './onboarding'
import { errorMessage } from './useWorkspace'

type Source = { path: string; profileId: string | null }
type Size = { files: number; bytes: number }
type Preview = Size & {
  source: Source
  origin: string
  name: string
  minecraft: string
  loader: Loader
  loaderVersion: string
  groups: (Size & { id: string; label: string })[]
}

const number = new Intl.NumberFormat('ru', { maximumFractionDigits: 1 })
const sizeText = (bytes: number) => bytes >= 1024 ** 3
  ? number.format(bytes / 1024 ** 3) + ' ГиБ'
  : bytes >= 1024 ** 2 ? number.format(bytes / 1024 ** 2) + ' МиБ'
    : bytes >= 1024 ? number.format(bytes / 1024) + ' КиБ' : number.format(bytes) + ' Б'

export function MigrationPanel({ onImported }: { onImported: (state: AppState) => void }) {
  const [results, setResults] = useState<Preview[]>([])
  const [selection, setSelection] = useState<Preview | null>(null)
  const [pending, setPending] = useState('')
  const [status, setStatus] = useState('')
  const [failure, setFailure] = useState('')
  const [confirm, setConfirm] = useState(false)

  const scan = async (manual: boolean) => {
    setPending(manual ? 'Открываем системный диалог…' : 'Ищем локальные установки…')
    setFailure('')
    setStatus('')
    setConfirm(false)
    try {
      const previews = await invoke<Preview[] | null>(manual ? 'migration_pick' : 'migration_discover')
      if (previews === null) return
      setResults(previews)
      setSelection(previews[0] ?? null)
      if (!previews.length) setStatus('Профили не найдены. Для переносной сборки выберите её папку.')
    } catch (error) {
      setFailure(errorMessage(error))
    } finally {
      setPending('')
    }
  }

  const copy = async () => {
    if (!selection) return
    setConfirm(false)
    setPending('Копируем файлы профиля…')
    setStatus('')
    setFailure('')
    try {
      const result = await invoke<AppState>('migration_import', { source: selection.source })
      setStatus('Профиль скопирован.')
      onImported(result)
    } catch (error) {
      setFailure(errorMessage(error))
    } finally {
      setPending('')
    }
  }

  return <section className="settings-row" aria-label="Перенос игрового профиля">
    <div>
      <h2>Импорт локальной установки</h2>
      <p className="settings-copy">Minecraft Launcher, Prism Launcher и MultiMC.</p>
    </div>
    <div className="journey-actions">
      <Action icon={<FolderOpen size={16} />} disabled={!desktop.available || !!pending} onClick={() => void scan(true)}>
        Выбрать папку
      </Action>
      <Action icon={<Search size={16} />} disabled={!desktop.available || !!pending} onClick={() => void scan(false)}>
        Найти на компьютере
      </Action>
    </div>
    {results.length > 1 && <ul className="system-device-list" aria-label="Обнаруженные профили">
      {results.map((item) => <li key={JSON.stringify(item.source)}>
        <div><strong>{item.name}</strong><small>{item.origin} · Minecraft {item.minecraft}</small></div>
        <Action tone="quiet" aria-pressed={item === selection} disabled={!!pending}
          onClick={() => { setSelection(item); setConfirm(false) }}>
          {item === selection ? 'Выбран' : 'Выбрать'}
        </Action>
      </li>)}
    </ul>}
    {selection && <>
      <div className="settings-device">
        <span className="detail-icon"><HardDrive size={20} /></span>
        <div><strong>{selection.name}</strong>
          <small>{selection.origin} · Minecraft {selection.minecraft} · {selection.loader} {selection.loaderVersion}</small>
          <small>{selection.source.path}</small>
          <small>Файлы · {number.format(selection.files)} • Место на диске · {sizeText(selection.bytes)}</small>
        </div>
      </div>
      {selection.groups.length > 0 && <ul className="system-device-list" aria-label="Импортируемые данные">
        {selection.groups.map((group) => <li key={group.id}>
          <div><strong>{group.label}</strong><small>{number.format(group.files)} шт. · {sizeText(group.bytes)}</small></div>
        </li>)}
      </ul>}
      {confirm ? <div className="settings-row">
        <p className="settings-copy">Скопировать выбранную установку в отдельную папку eekrCraft?</p>
        <div className="journey-actions">
          <Action onClick={() => setConfirm(false)}>Отмена</Action>
          <Action tone="primary" icon={<Import size={16} />} onClick={() => void copy()}>Копировать файлы</Action>
        </div>
      </div> : <Action tone="primary" icon={<Import size={16} />} disabled={!!pending} onClick={() => setConfirm(true)}>
        Импортировать профиль
      </Action>}
    </>}
    {(pending || status) && <p className="settings-copy" role="status">{pending || status}</p>}
    {failure && <p className="settings-copy" role="alert">{failure}</p>}
  </section>
}
