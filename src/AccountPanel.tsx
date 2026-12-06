import { UserRound } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { ReactNode } from 'react'
import { desktop } from './desktop'
import type { Account } from './onboarding'
import { validNickname } from './onboarding'
import { skinApi, useSkinImage } from './skins'
import type { SkinEntry } from './skins'
import { errorMessage } from './useWorkspace'

export function useMicrosoftLogin() {
  const [busy, setBusy] = useState(false)
  const [stage, setStage] = useState('')
  const [error, setError] = useState('')
  const login = async (onSuccess: (account: Account) => void) => {
    if (busy) return
    setError('')
    setStage('Подготовка входа…')
    setBusy(true)
    try {
      onSuccess(await desktop.microsoftLogin(setStage))
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setBusy(false)
      setStage('')
    }
  }
  const cancel = () => { void desktop.cancelMicrosoftLogin().catch((failure: unknown) => setError(errorMessage(failure))) }
  const openOfficial = () => {
    setError('')
    void desktop.openOfficialMinecraft().catch((failure: unknown) => setError(errorMessage(failure)))
  }
  return { busy, stage, error, login, cancel, openOfficial }
}

export function AccountSkin({ account, fallback }: { account: Account; fallback?: ReactNode }) {
  const guest = account.kind === 'guest' ? account.id : undefined
  const [local, setLocal] = useState<{ guest: string; entry?: SkinEntry } | null>(null)
  useEffect(() => {
    if (!guest || !desktop.available) return
    let active = true
    let request = 0
    const refresh = () => {
      const current = ++request
      void skinApi.library(guest).then((library) => {
        if (active && current === request) setLocal({ guest, entry: library.items.find((item) => item.id === library.selectedId) })
      }, () => undefined)
    }
    const subscription = skinApi.onChange(refresh)
    refresh()
    return () => {
      active = false
      void subscription.then((unlisten) => unlisten(), () => undefined)
    }
  }, [guest])
  const entry = local?.guest === guest ? local?.entry : undefined
  const localUrl = useSkinImage(entry?.id)
  const url = guest ? localUrl : account.skinUrl
  if (!url) return fallback ?? <UserRound size={20} aria-hidden="true" />
  const backgroundImage = `url("${url}")`
  const backgroundSize = guest && entry ? `192px ${3 * entry.height}px` : undefined
  return <span className="account-skin" aria-hidden="true"
    style={{ backgroundImage, backgroundSize, backgroundPosition: guest ? '-24px -24px' : undefined }}>
    <span style={{ backgroundImage, backgroundSize, backgroundPosition: guest ? '-120px -24px' : undefined }} />
  </span>
}

export function AccountPanel({ account, accounts, microsoftLoginAvailable }: {
  account: Account; accounts: Account[]; microsoftLoginAvailable: boolean
}) {
  const [guest, setGuest] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [removing, setRemoving] = useState<string | null>(null)
  const oauth = useMicrosoftLogin()
  const run = async (operation: () => Promise<unknown>) => {
    setBusy(true)
    setError('')
    try {
      await operation()
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }
  return <div className="game-panel">
    <h3>Microsoft · Minecraft: Java Edition</h3>
    <p>{microsoftLoginAvailable ? 'Вход откроется в браузере. После подтверждения вернитесь в eekrCraft.'
      : 'Вход в eekrCraft ожидает одобрения Microsoft. Сейчас для игры можно войти в официальном Minecraft Launcher.'}</p>
    <div className="shell-inline">
      {microsoftLoginAvailable
        ? <button className="shell-button shell-button--primary" type="button" disabled={busy || oauth.busy}
          onClick={() => void oauth.login(() => undefined)}>Войти через Microsoft</button>
        : <button className="shell-button shell-button--primary" type="button" disabled={!desktop.available}
          onClick={oauth.openOfficial}>Официальный Minecraft Launcher ↗</button>}
      {oauth.busy && <button className="shell-button" type="button" onClick={oauth.cancel}>Отмена</button>}
    </div>
    {oauth.stage && <p role="status">{oauth.stage}</p>}
    {(error || oauth.error) && <p role="alert">{error || oauth.error}</p>}
    <h3>Аккаунты eekrCraft</h3>
    <div className="shell-list">{(accounts.length ? accounts : [account]).map((entry) => <div key={entry.id ?? entry.name}>
      <AccountSkin account={entry} />
      <span><strong>{entry.name}</strong><small>{entry.kind === 'microsoft' ? 'Microsoft · доступ проверен при входе' : 'Локальный аккаунт'}</small></span>
      {entry.id && <div className="shell-inline">
        <button className="shell-button" type="button" disabled={entry.id === account.id || busy || oauth.busy}
          onClick={() => void run(() => desktop.selectAccount(entry.id!))}>{entry.id === account.id ? 'Основной' : 'Сделать основным'}</button>
        {accounts.length > 1 && (removing === entry.id
          ? <><button className="shell-button" type="button" disabled={busy} onClick={() => {
            setRemoving(null)
            void run(() => desktop.removeAccount(entry.id!))
          }}>Удалить аккаунт</button><button className="shell-button" type="button" onClick={() => setRemoving(null)}>Отмена</button></>
          : <button className="shell-button" type="button" disabled={busy || oauth.busy}
            onClick={() => setRemoving(entry.id!)}>Удалить…</button>)}
      </div>}
    </div>)}</div>
    <form className="shell-inline" onSubmit={(event) => {
      event.preventDefault()
      if (validNickname(guest)) void run(async () => { await desktop.addGuest(guest); setGuest('') })
    }}>
      <label className="control-field"><span>Никнейм гостя</span>
        <input autoComplete="off" maxLength={16} value={guest} onChange={(event) => setGuest(event.target.value)} />
      </label>
      <button className="shell-button" type="submit" disabled={!validNickname(guest) || !desktop.available || busy || oauth.busy}>Добавить гостя</button>
    </form>
  </div>
}
