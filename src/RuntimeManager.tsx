import { Download, HardDrive, Trash2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { desktop } from './desktop'
import type { ManagedRuntime } from './desktop'
import { Action } from './JourneyControls'
import { errorMessage } from './useWorkspace'

const mebibyte = 1024 ** 2
const formatSize = new Intl.NumberFormat('ru', { maximumFractionDigits: 1 })

export function RuntimeManager({ path, preferred, onChange }: {
  path: string
  preferred: string
  onChange: () => void
}) {
  const [version, setVersion] = useState('')
  const [runtimes, setRuntimes] = useState<ManagedRuntime[]>([])
  const [pending, setPending] = useState('')
  const [confirm, setConfirm] = useState<string | null>(null)
  const [message, setMessage] = useState('')
  const [failure, setFailure] = useState(false)

  useEffect(() => {
    if (!desktop.available) return
    let active = true
    void desktop.listManagedJava().then((items) => {
      if (active) setRuntimes(items)
    }).catch((error: unknown) => {
      if (!active) return
      setFailure(true)
      setMessage(errorMessage(error))
    })
    return () => { active = false }
  }, [path])

  const run = async (label: string, operation: () => Promise<string>) => {
    setPending(label)
    setMessage('')
    setFailure(false)
    try {
      const completed = await operation()
      setRuntimes(await desktop.listManagedJava())
      onChange()
      setMessage(completed)
    } catch (error) {
      setFailure(true)
      setMessage(errorMessage(error))
    } finally {
      setPending('')
    }
  }

  const major = Number(version.trim() || preferred)
  const valid = Number.isInteger(major) && major >= 8 && major <= 99
  return <>
    <div className="settings-device">
      <span className="detail-icon"><HardDrive size={20} /></span>
      <div>
        <strong>Java лаунчера</strong>
        <small>При установке Minecraft eekrCraft берёт версию Java из метаданных игры.</small>
      </div>
    </div>
    <div className="system-path">
      <label className="control-field">
        <span>Основная версия Java</span>
        <input type="number" min={8} max={99} step={1} placeholder={preferred} value={version}
          disabled={!!pending} onChange={(event) => setVersion(event.target.value)} />
      </label>
      <Action icon={<Download size={16} />} disabled={!valid || !!pending || !desktop.available} onClick={() => {
        void run('Устанавливаем Java…', async () => {
          const java = await desktop.installManagedJava(major)
          return 'Доступна Java ' + java.version + '.'
        })
      }}>Установить или обновить</Action>
    </div>
    {runtimes.length > 0 && <ul className="system-device-list" aria-label="Управляемые установки Java">
      {runtimes.map(({ id, installation, size }) => <li key={id}>
        <div>
          <strong>Java {installation.version}{installation.architecture ? ' · ' + installation.architecture : ''}</strong>
          <small>{formatSize.format(size / mebibyte)} МиБ · {installation.path}</small>
          {confirm === id && <small>Удалить эту установку Java?</small>}
        </div>
        {confirm === id ? <>
          <Action tone="quiet" disabled={!!pending} onClick={() => setConfirm(null)}>Отмена</Action>
          <Action disabled={!!pending} onClick={() => {
            setConfirm(null)
            void run('Удаляем Java…', async () => {
              await desktop.removeManagedJava(id)
              return 'Установка Java удалена.'
            })
          }}>Удалить</Action>
        </> : <Action tone="quiet" icon={<Trash2 size={16} />} disabled={!!pending}
          aria-label={'Удалить Java ' + installation.version} onClick={() => setConfirm(id)}>Удалить</Action>}
      </li>)}
    </ul>}
    {(pending || message) && <p className="settings-copy" role={failure ? 'alert' : 'status'}>{pending || message}</p>}
  </>
}
