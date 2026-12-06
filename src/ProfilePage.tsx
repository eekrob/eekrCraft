import {
  Anvil, Box, Check, Compass, Flame, FolderOpen, Layers3, Mountain, Sparkles, Trees,
} from 'lucide-react'
import { useEffect, useId, useState } from 'react'
import { desktop } from './desktop'
import type { MinecraftVersionKind, MinecraftVersionManifest } from './desktop'
import { Action, Choice, JourneyActions, Toggle } from './JourneyControls'
import { loaders, profileIcons } from './onboarding'
import type { Account, Loader, Profile } from './onboarding'
import { errorMessage } from './useWorkspace'

const icons = { box: Box, compass: Compass, mountain: Mountain, sparkles: Sparkles, trees: Trees, flame: Flame }
const marks = {
  Vanilla: '#a5d6a7', Fabric: '#d8c6a5', Forge: '#e9c28e', NeoForge: '#f0a481', Quilt: '#cbb4ee', OptiFine: '#efa4a7',
}
const versionKinds: Record<MinecraftVersionKind, string> = {
  release: 'Релизы', snapshot: 'Снапшоты', old_beta: 'Бета', old_alpha: 'Альфа',
}
const versionIdentifier = /^[A-Za-z0-9][A-Za-z0-9.+_-]{0,47}$/

function LoaderMark({ loader }: { loader: Loader }) {
  if (loader === 'Forge') return <Anvil size={26} strokeWidth={1.6} aria-hidden="true" />
  if (loader === 'OptiFine') return <span className="loader-monogram" aria-hidden="true">OF</span>
  return <svg viewBox="0 0 32 32" width="31" height="31" aria-hidden="true" fill="none">
    {loader === 'Vanilla' && <>
      <path d="m16 3 12 6.5-12 6.7L4 9.5 16 3Z" fill="currentColor" />
      <path d="M4 10.8 15 17v12L4 22.8v-12Z" fill="currentColor" opacity=".52" />
      <path d="m17 17 11-6.2v12L17 29V17Z" fill="currentColor" opacity=".75" />
    </>}
    {loader === 'Fabric' && <>
      <path d="m4.5 15 7-10 14 2 3 11-7 9-14-2-3-10Z" fill="currentColor" opacity=".76" />
      <path d="m11.5 5 4 9.5L28.5 18m-13-3.5-8 10.5m8-10.5 6 12.5" stroke="var(--loader-dark)" strokeWidth="1.5" />
      <path d="m6 13 3.5-5m13 14 2.5-3" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </>}
    {loader === 'NeoForge' && <>
      <path d="M3 5.2 13.2 10h5.6L29 5.2l-3.5 15.2L16 28l-9.5-7.6L3 5.2Z" fill="currentColor" />
      <path d="m6.3 17.8 8.6 3.2 1.1 3.7 1.1-3.7 8.6-3.2-.2 2.6L16 28l-9.5-7.6-.2-2.6Z" fill="var(--loader-dark)" opacity=".8" />
      <path d="M10 15.5h2.5m7 0H22" stroke="var(--loader-dark)" strokeWidth="2" strokeLinecap="round" />
    </>}
    {loader === 'Quilt' && <>
      <path d="m16 2 6.8 6.8L16 15 9.2 8.8 16 2Zm14 14-6.8 6.8L17 16l6.2-6.8L30 16ZM16 30l-6.8-6.8L16 17l6.8 6.2L16 30ZM2 16l6.8-6.8L15 16l-6.2 6.8L2 16Z" fill="currentColor" />
      <path d="M16 9v14m-7-7h14" stroke="var(--loader-dark)" strokeWidth="1.3" />
    </>}
  </svg>
}

type ProfilePageProps = {
  profile: Profile
  setProfile: (profile: Profile) => void
  manualJava: string
  back: () => void
  skip: () => void
  next: () => void
  reduced: boolean
}

export function ProfilePage({ profile, setProfile, manualJava, back, skip, next, reduced }: ProfilePageProps) {
  return <ProfileEditor profile={profile} setProfile={setProfile} manualJava={manualJava} reduced={reduced}
    onSubmit={next} firstRun={{ back, skip }} title="Во что будем играть?" submitLabel="Продолжить с профилем" />
}

type ProfileEditorProps = Pick<ProfilePageProps, 'profile' | 'setProfile' | 'manualJava' | 'reduced'> & {
  onSubmit: () => void
  onCancel?: () => void
  firstRun?: { back: () => void; skip: () => void }
  title?: string
  submitLabel?: string
  pending?: boolean
  accounts?: Account[]
}

export function ProfileEditor({ profile, setProfile, manualJava, onSubmit, onCancel, accounts = [],
  firstRun, title = 'Игровой профиль', submitLabel = 'Сохранить профиль', pending = false }: ProfileEditorProps) {
  const [manifest, setManifest] = useState<MinecraftVersionManifest | null>(null)
  const [versionKind, setVersionKind] = useState<MinecraftVersionKind | null>(null)
  const [compatibleLoaders, setCompatibleLoaders] = useState<string[]>([])
  const [manifestError, setManifestError] = useState('')
  const [loaderError, setLoaderError] = useState('')
  const [javaError, setJavaError] = useState('')
  const [pickingJava, setPickingJava] = useState(false)
  const [detailsOpen, setDetailsOpen] = useState(false)
  const minecraftVersions = useId()
  const compatibleLoaderVersions = useId()
  useEffect(() => {
    if (!desktop.available) return
    let active = true
    void desktop.minecraftVersions().then((result) => {
      if (active) setManifest(result)
    }).catch((error: unknown) => {
      if (active) setManifestError(errorMessage(error))
    })
    return () => { active = false }
  }, [])
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setCompatibleLoaders([])
      setLoaderError('')
      if (!desktop.available || !versionIdentifier.test(profile.minecraft)
        || profile.loader === 'Vanilla' || profile.loader === 'OptiFine') return
      void desktop.minecraftLoaderVersions(profile.loader, profile.minecraft).then((result) => {
        if (active) setCompatibleLoaders(result)
      }).catch((error: unknown) => {
        if (active) setLoaderError(errorMessage(error))
      })
    }, 350)
    let active = true
    return () => { active = false; window.clearTimeout(timer) }
  }, [profile.loader, profile.minecraft])
  const name = profile.name.trim()
  const kind = versionKind ?? manifest?.versions.find((item) => item.id === profile.minecraft)?.type ?? 'release'
  const suggestions = (manifest?.versions ?? []).filter((item) => item.type === kind)
  const availableAccounts = accounts.filter((account) => account.id)
  const pickJava = async () => {
    setPickingJava(true)
    setJavaError('')
    try {
      const java = await desktop.pickJava()
      if (java) setProfile({ ...profile, javaPath: java.path, autoJava: false })
    } catch (error) {
      setJavaError(errorMessage(error))
    } finally {
      setPickingJava(false)
    }
  }
  const valid = name.length >= 2 && versionIdentifier.test(profile.minecraft)
  return <form className="profile-form" onSubmit={(event) => {
    event.preventDefault()
    if (valid && !pending) onSubmit()
  }}>
    <div className="journey-title-row">
      <div>{firstRun ? <><h1 tabIndex={-1}>{title}</h1><p>Создайте первый игровой профиль</p></> : <h2>{title}</h2>}</div>
      <span className="review-count"><Layers3 size={15} /> Java Edition</span>
    </div>
    <div className="loader-grid" role="group" aria-label="Загрузчик">
      {(Object.keys(loaders) as Loader[]).map((loader) => <button type="button" className="loader-card" aria-pressed={profile.loader === loader}
        key={loader} disabled={loader === 'OptiFine'}
        onClick={() => setProfile({ ...profile, loader, loaderVersion: loader === 'Vanilla' ? '' : 'recommended', source: undefined })}>
        <span className="loader-mark" style={{ color: marks[loader] }}><LoaderMark loader={loader} /></span>
        <span><strong>{loader}</strong><small>{loader === 'OptiFine' ? 'Автоустановка недоступна' : loaders[loader].description}</small></span>
        {profile.loader === loader && <Check size={16} className="done-check" aria-hidden="true" />}
      </button>)}
    </div>

    <div className="profile-options">
      <div className="settings-form-grid">
        <label className="control-field"><span>Название профиля</span>
          <input value={profile.name} maxLength={36} placeholder="Мой первый мир"
            autoComplete="off" onChange={(event) => setProfile({ ...profile, name: event.target.value })} /></label>
        <Choice label="Тип версии Minecraft" value={kind}
          options={Object.entries(versionKinds).map(([value, label]) => ({ value, label }))}
          onChange={(value) => {
            const nextKind = value as MinecraftVersionKind
            setVersionKind(nextKind)
            const next = manifest?.versions.find((item) => item.type === nextKind)
            if (next) setProfile({ ...profile, minecraft: next.id, loaderVersion: profile.loader === 'Vanilla' ? '' : 'recommended' })
          }} />
        <label className="control-field"><span>Версия Minecraft</span>
          <input value={profile.minecraft} maxLength={48} list={minecraftVersions} autoComplete="off"
            onChange={(event) => setProfile({ ...profile, minecraft: event.target.value, loaderVersion: profile.loader === 'Vanilla' ? '' : 'recommended' })} />
          <datalist id={minecraftVersions}>{suggestions.map((item) => <option key={item.id} value={item.id} />)}</datalist>
        </label>
        {profile.loader !== 'Vanilla' && profile.loader !== 'OptiFine' && <label className="control-field">
          <span>Версия загрузчика</span>
          <input value={profile.loaderVersion === 'recommended' ? '' : profile.loaderVersion}
            list={compatibleLoaderVersions} maxLength={48} autoComplete="off" placeholder="Рекомендуемая версия"
            onChange={(event) => setProfile({ ...profile, loaderVersion: event.target.value || 'recommended' })} />
          <datalist id={compatibleLoaderVersions}>{compatibleLoaders.map((version) => <option key={version} value={version} />)}</datalist>
        </label>}
      </div>
      {(manifestError || loaderError) && <p className="settings-copy" role="status">{manifestError || loaderError}</p>}
      <div className="profile-preferences">
        <div className="profile-icon-picker"><strong>Иконка профиля</strong><div role="group" aria-label="Иконка профиля">
          {profileIcons.map((icon, index) => {
            const Icon = icons[icon]
            const label = ['Блок', 'Компас', 'Горы', 'Звёзды', 'Лес', 'Огонь'][index]
            return <button type="button" key={icon} title={label} aria-label={label} aria-pressed={profile.icon === icon}
              onClick={() => setProfile({ ...profile, icon })}><Icon size={17} /></button>
          })}
        </div></div>
        <Toggle label="Автоматически подобрать Java" description={profile.autoJava
          ? 'По требованиям выбранной версии Minecraft' : 'Настройка клиента · ' + manualJava}
          checked={profile.autoJava} onChange={(autoJava) => setProfile({ ...profile, autoJava, javaPath: autoJava ? null : profile.javaPath })} />
      </div>
      {!profile.autoJava && <div className="system-path">
        <label className="control-field"><span>Java для профиля</span>
          <input readOnly value={profile.javaPath ?? ''} placeholder="Используется настройка клиента" /></label>
        <Action icon={<FolderOpen size={16} />} disabled={!desktop.available || pickingJava} onClick={() => void pickJava()}>Выбрать Java</Action>
      </div>}
      {javaError && <p className="settings-copy" role="alert">{javaError}</p>}
      {!firstRun && <Action tone="quiet" aria-expanded={detailsOpen} onClick={() => setDetailsOpen(!detailsOpen)}>
        {detailsOpen ? 'Свернуть параметры профиля' : 'Дополнительные параметры профиля'}
      </Action>}
      {!firstRun && detailsOpen && <>
        <div className="settings-form-grid">
          <label className="control-field"><span>Описание</span>
            <input maxLength={2000} value={profile.description ?? ''} onChange={(event) => setProfile({ ...profile, description: event.target.value })} /></label>
          <label className="control-field"><span>Категория</span>
            <input maxLength={64} value={profile.category ?? ''} onChange={(event) => setProfile({ ...profile, category: event.target.value })} /></label>
          {!!availableAccounts.length && <Choice label="Аккаунт профиля" value={profile.accountId ?? ''}
            options={[{ value: '', label: 'Текущий аккаунт лаунчера' }, ...availableAccounts.map((account) => ({
              value: account.id!, label: account.name + (account.kind === 'guest' ? ' · Гость' : ' · Microsoft'),
            }))]} onChange={(accountId) => setProfile({ ...profile, accountId: accountId || null })} />}
          <label className="control-field"><span>Память, ГиБ</span>
            <input type="number" min={1} max={128} value={profile.memory ?? ''} placeholder="Настройка клиента"
              onChange={(event) => setProfile({ ...profile, memory: event.target.value ? event.target.valueAsNumber : null })} /></label>
          <label className="control-field"><span>Ширина окна</span>
            <input type="number" min={320} max={8192} value={profile.width ?? ''}
              onChange={(event) => setProfile({ ...profile, width: event.target.value ? event.target.valueAsNumber : null })} /></label>
          <label className="control-field"><span>Высота окна</span>
            <input type="number" min={240} max={8192} value={profile.height ?? ''}
              onChange={(event) => setProfile({ ...profile, height: event.target.value ? event.target.valueAsNumber : null })} /></label>
        </div>
        <label className="control-field"><span>Аргументы JVM</span>
          <input maxLength={8192} value={profile.jvm ?? ''} placeholder="Настройка клиента"
            onChange={(event) => setProfile({ ...profile, jvm: event.target.value || null })} /></label>
        <div className="settings-toggle-grid">
          <Toggle label="Полноэкранный запуск" checked={profile.fullscreen ?? false} onChange={(fullscreen) => setProfile({ ...profile, fullscreen })} />
          <Toggle label="Закрепить в избранном" checked={profile.favorite ?? false} onChange={(favorite) => setProfile({ ...profile, favorite })} />
        </div>
      </>}
    </div>
    {firstRun ? <JourneyActions back={firstRun.back} skip={firstRun.skip} nextType="submit" nextLabel={submitLabel} disabled={!valid || pending} />
      : <footer className="journey-actions">
        {onCancel && <Action onClick={onCancel}>Отмена</Action>}
        <Action type="submit" tone="primary" disabled={!valid || pending}>{submitLabel}</Action>
      </footer>}
  </form>
}
