import { isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'
import { discoverApi, transferFraction } from './discoverApi'
import type { DiscoverTransfer } from './discoverApi'
import './discover.css'

const transferLabels: Record<DiscoverTransfer['status'], string> = {
  running: 'В процессе',
  succeeded: 'Завершена',
  failed: 'Ошибка',
  cancelled: 'Отменена',
}
const fileSize = new Intl.NumberFormat('ru', { maximumFractionDigits: 1 })

function sizeInMiB(bytes: number) {
  return `${fileSize.format(bytes / 1048576)} МБ`
}

export function DiscoverTransfers() {
  const [transfers, setTransfers] = useState<DiscoverTransfer[]>([])
  const [cancelling, setCancelling] = useState<string[]>([])
  const [error, setError] = useState('')
  const native = isTauri()

  useEffect(() => {
    if (!native) return
    let active = true
    let request = 0
    let pending: number | undefined
    const refresh = () => {
      pending = undefined
      const current = ++request
      void discoverApi.transfers().then((result) => {
        if (active && current === request) {
          setTransfers(result)
          setCancelling((previous) => previous.filter((id) => result.some((item) => item.id === id && item.status === 'running')))
        }
      }).catch((failure) => {
        if (active && current === request) setError(String(failure))
      })
    }
    const subscription = listen('modrinth-transfers-changed', () => {
      if (active && pending === undefined) pending = window.setTimeout(refresh, 200)
    })
    void subscription.then(() => {
      if (active) refresh()
    }).catch(() => {
      if (active) refresh()
    })
    return () => {
      active = false
      if (pending !== undefined) window.clearTimeout(pending)
      void subscription.then((unlisten) => unlisten()).catch(() => undefined)
    }
  }, [native])

  const cancel = (id: string) => {
    setError('')
    setCancelling((previous) => [...previous, id])
    void discoverApi.cancel(id).catch((failure) => {
      setError(String(failure))
      setCancelling((previous) => previous.filter((key) => key !== id))
    })
  }
  if (!native) return null

  const ordered = [...transfers.filter(({ status }) => status === 'running'),
    ...transfers.filter(({ status }) => status !== 'running')]
  return <section className="discover-transfer-history" aria-labelledby="modrinth-transfers-title">
    <h2 id="modrinth-transfers-title">Modrinth</h2>
    {error && <p className="discover-error" role="alert">{error}</p>}
    {ordered.length ? <ul>
      {ordered.map(({ id, label, status, progress, error }) => {
        const running = status === 'running'
        const waitingForCancel = cancelling.includes(id)
        return <li className="discover-transfer" key={id}>
          <div className="discover-transfer__description">
            <strong>{label}</strong>
            <small>{waitingForCancel ? 'Отменяем…' : transferLabels[status]}</small>
            {running && progress && <small>{progress.file}{progress.file_size ?
              ` · ${sizeInMiB(progress.bytes)} из ${sizeInMiB(progress.file_size)}` : ''}</small>}
            {error && <small className="discover-transfer__error">{error}</small>}
          </div>
          {running && <>
            <progress max={1} value={transferFraction(progress)} aria-label={`Ход загрузки ${label}`} />
            <button type="button" className="shell-button" disabled={waitingForCancel} onClick={() => cancel(id)}>Отменить</button>
          </>}
        </li>
      })}
    </ul> : <p className="shell-note">Загрузок Modrinth пока нет.</p>}
  </section>
}
