import {
  ArrowLeft, ArrowRight, Bell, Box, Check, ChevronDown, ChevronRight, Clock3,
  FileInput, FolderOpen, Gamepad2, Map, Pencil, Play, Plus, Puzzle, Radio, Trash2, UserRound, X,
} from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import type { CSSProperties, ReactNode } from 'react'
import { desktop } from './desktop'
import type { LocalProfile } from './desktop'
import { AccountSkin } from './AccountPanel'
import { DiscoverTransfers } from './DiscoverTransfers'
import { MigrationPanel } from './MigrationPanel'
import { DoctorPanel, GamePanel, VaultPanel, gameApi } from './GamePanel'
import type { useGameLauncher } from './GamePanel'
import { LauncherCommandMenu } from './CommandPalette'
import { DynamicWaveNavigation } from './DynamicWaveNavigation'
import { HomeArrangement, RecentWorlds } from './HomePersonalization'
import type { HomePreferences } from './homeSettings'
import { LiveWallpaper } from './LiveWallpaper'
import { InstalledMods, ServerManager, WorldManager } from './LauncherSections'
import { defaultRoute, routeTitle, sections, useNavigationController } from './NavigationController'
import type { Route } from './NavigationController'
import { defaultProfile } from './onboarding'
import type { Account, Profile, Settings } from './onboarding'
import { ProfileEditor } from './ProfilePage'
import { SettingsManager } from './SettingsPage'
import type { SettingsCategory } from './SettingsPage'
import { useGameInventory } from './useGameInventory'
import { useUpdateCenter } from './UpdatePanel'
import { VersionDownloads } from './VersionDownloads'
import riverArtwork from './assets/river-dawn.webp'
import './launcher.css'

const DiscoverCatalog = lazy(() => import('./DiscoverCatalog').then(({ DiscoverCatalog }) => ({ default: DiscoverCatalog })))
const StudioPanel = lazy(() => import('./StudioPanel').then(({ StudioPanel }) => ({ default: StudioPanel })))
const OptimizePanel = lazy(() => import('./OptimizePanel').then(({ OptimizePanel }) => ({ default: OptimizePanel })))

export type SavedProfile = LocalProfile

export type LauncherShellProps = {
  account: Account
  accounts: Account[]
  microsoftLoginAvailable: boolean
  game: ReturnType<typeof useGameLauncher>
  settings: Settings
  savedPaths?: Settings['paths']
  updateSettings: (patch: Partial<Settings>) => void
  reduced: boolean
  resetFirstRun: () => void
  profiles: SavedProfile[]
  selectedProfileId: string | null
  saveProfile: (id: string | null, profile: Profile) => Promise<void>
  selectProfile: (id: string) => Promise<void>
  deleteProfile: (id: string) => Promise<void>
  openGameFolder: () => Promise<void>
  version: string
}

type Navigate = (route: Route) => void
type RunOperation = <T>(operation: () => Promise<T>) => Promise<boolean>
type PanelName = 'account' | 'messages'

const skinColors = ['#302920', '#755443', '#a16e51', '#bf8764', '#d2a27c', '#cedcda', '#4b6980', '#463439']
const skinRows = ['00011100', '00112100', '01222210', '12233421', '23533532', '23633632', '23372332', '12333321']
const settingsCategories: readonly SettingsCategory[] = ['general', 'runtime', 'design', 'wallpaper', 'home', 'performance', 'storage', 'integrations', 'accounts', 'skin', 'updates', 'about']
const glide = [.22, 1, .36, 1] as const
const routes = {
  profiles: defaultRoute('play'),
  create: { section: 'play', action: 'new' },
  edit: { section: 'play', action: 'edit' },
  launch: { section: 'play', action: 'launch' },
  versions: { section: 'play', action: 'version' },
  activity: { section: 'home', action: 'activity' },
  news: { section: 'home', action: 'news' },
  addServer: { section: 'servers', action: 'create' },
  importProfile: { section: 'play', action: 'import' },
  createPack: { section: 'packs', action: 'create' },
  modCatalog: { section: 'mods', action: 'catalog' },
  account: { section: 'settings', action: 'accounts' },
} satisfies Record<string, Route>

function SkinAvatar() {
  return <span aria-hidden="true" className="skin-avatar">
    {skinRows.join('').split('').map((pixel, index) => <i key={index} style={{ backgroundColor: skinColors[Number(pixel)] }} />)}
  </span>
}

function AccountManager({ account, accounts, navigate, select, updateVersion }: {
  account: Account; accounts: Account[]; navigate: Navigate; select: (id: string) => void; updateVersion?: string
}) {
  const [panel, setPanel] = useState<PanelName | null>(null)
  const root = useRef<HTMLDivElement>(null)
  const accountButton = useRef<HTMLButtonElement>(null)
  const messagesButton = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    if (!panel) return
    const pointerDown = (event: PointerEvent) => {
      if (event.target instanceof Node && !root.current?.contains(event.target)) setPanel(null)
    }
    const keyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      setPanel(null)
      const trigger = panel === 'account' ? accountButton : messagesButton
      trigger.current?.focus()
    }
    document.addEventListener('pointerdown', pointerDown)
    document.addEventListener('keydown', keyDown)
    return () => {
      document.removeEventListener('pointerdown', pointerDown)
      document.removeEventListener('keydown', keyDown)
    }
  }, [panel])

  return <div ref={root} className="shell-identity">
    <button ref={messagesButton} type="button" className="shell-icon-button" aria-label="Уведомления"
      title="Уведомления" aria-expanded={panel === 'messages'} onClick={() => setPanel(panel === 'messages' ? null : 'messages')}>
      <Bell size={17} strokeWidth={1.7} aria-hidden="true" />
    </button>
    <button ref={accountButton} type="button" className="shell-user" aria-label={`Аккаунты · ${account.name}`}
      aria-expanded={panel === 'account'} onClick={() => setPanel(panel === 'account' ? null : 'account')}>
      <AccountSkin account={account} fallback={<SkinAvatar />} /><span>{account.name}</span><ChevronDown size={14} aria-hidden="true" />
    </button>
    {panel !== null && <section className="shell-popover" aria-label={panel === 'account' ? 'Аккаунты' : 'Уведомления'}>
      {panel === 'account'
        ? <>
          <strong>Аккаунты</strong>
          <p><UserRound size={15} aria-hidden="true" /> {account.name} <Check size={14} aria-label="Текущий аккаунт" /></p>
          {accounts.filter((entry) => entry.id && entry.id !== account.id).map((entry) =>
            <button type="button" className="shell-button" key={entry.id} onClick={() => {
              setPanel(null)
              select(entry.id!)
            }}>{entry.name} · {entry.kind === 'microsoft' ? 'Microsoft' : 'Гость'}</button>)}
          <button type="button" className="shell-button" onClick={() => { setPanel(null); navigate(routes.account) }}>
            {account.kind === 'guest' ? 'Вход Microsoft' : 'Управление аккаунтами'}
          </button>
        </>
        : <><strong>Уведомления</strong>{updateVersion
          ? <button type="button" className="shell-button" onClick={() => { setPanel(null); navigate({ section: 'settings', action: 'updates' }) }}>
            Доступна версия {updateVersion}</button>
          : <p>Новых уведомлений нет.</p>}</>}
    </section>}
  </div>
}

function SectionHeading({ title, description, children }: { title: string; description?: string; children?: ReactNode }) {
  return <div className="shell-section-heading">
    <div><h1>{title}</h1>{description && <p>{description}</p>}</div>
    {children}
  </div>
}

function UserActivity({ activeProfile, recentWorld }: { activeProfile?: SavedProfile; recentWorld?: string }) {
  const seconds = activeProfile?.playSeconds ?? 0
  const minutes = Math.floor(seconds / 60)
  const time = seconds === 0 ? 'Нет сессий' : minutes === 0 ? 'Меньше минуты'
    : minutes < 60 ? minutes + ' мин'
      : Math.floor(minutes / 60) + ' ч ' + (minutes % 60) + ' мин'
  const activity = [
    { icon: Gamepad2, label: 'Текущий профиль', value: activeProfile?.name ?? 'Не выбран' },
    { icon: Map, label: 'Недавний мир', value: recentWorld ?? 'Нет записей' },
    { icon: Clock3, label: 'Игровое время', value: time },
    ...(activeProfile?.lastPlayedAt ? [{
      icon: Clock3, label: 'Последняя сессия',
      value: new Intl.DateTimeFormat('ru', { dateStyle: 'short', timeStyle: 'short' }).format(activeProfile.lastPlayedAt * 1000),
    }] : []),
  ]
  return <dl className="shell-activity">
    {activity.map(({ icon: Icon, label, value }) => <div key={label}>
      <Icon size={17} strokeWidth={1.6} aria-hidden="true" /><dt>{label}</dt><dd>{value}</dd>
    </div>)}
  </dl>
}

function News() {
  return <div className="shell-news">
    <details>
      <summary><img src={riverArtwork} alt="" loading="lazy" decoding="async" />
        <span><small>Minecraft · Архив</small><strong>Tricky Trials</strong><span>Залы испытаний в Java Edition 1.21.</span></span>
        <ChevronRight size={17} aria-hidden="true" />
      </summary>
      <p>Под землёй появились процедурные залы с ловушками и наградами. В обновлении 1.21 также появились вихрь, булава и автоматический верстак. Источник — журнал выпуска Minecraft Java Edition.</p>
    </details>
    <details>
      <summary><span className="shell-news__wordmark" aria-hidden="true">eekr</span>
        <span><small>eekrCraft</small><strong>Теперь на Tauri 2</strong><span>Нативное окно и локальные игровые профили.</span></span>
        <ChevronRight size={17} aria-hidden="true" />
      </summary>
      <p>Лаунчер ищет установленную Java, показывает характеристики системы и хранит настройки и профили на компьютере.</p>
    </details>
  </div>
}

function Home({ account, activeProfile, modCount, worlds, preferences, navigate, openGameFolder }: {
  account: Account
  activeProfile?: SavedProfile
  modCount?: number
  worlds?: string[]
  preferences: HomePreferences
  navigate: Navigate
  openGameFolder: () => void
}) {
  const quickActions = [
    { name: 'Создать сборку', icon: Box, action: () => navigate(routes.createPack) },
    { name: 'Установить моды', icon: Puzzle, action: () => navigate(routes.modCatalog) },
    { name: 'Импортировать профиль', icon: FileInput, action: () => navigate(routes.importProfile) },
    { name: 'Открыть папку игры', icon: FolderOpen, action: openGameFolder },
    { name: 'Добавить сервер', icon: Radio, action: () => navigate(routes.addServer) },
  ]

  return <>
    <h1 className="shell-greeting">С возвращением, <span>{account.name}</span>!</h1>
    <HomeArrangement preferences={preferences} regions={{
      profile: <section className="shell-hero" aria-label="Игровой профиль">
        <img src={riverArtwork} alt="Река на рассвете среди леса и блочных гор" decoding="async" fetchPriority="high" />
        <div className="shell-hero__content">
          <span className="shell-hero__edition"><Gamepad2 size={16} aria-hidden="true" /> Minecraft Java Edition</span>
          <h2>{activeProfile?.name ?? 'Ваш первый мир'}</h2>
          {activeProfile
            ? <p className="shell-hero__metadata"><span>Minecraft {activeProfile.minecraft}</span><span>{activeProfile.loader}</span>
              <span>{modCount === undefined ? 'Моды не проверены' : `Моды: ${modCount}`}</span></p>
            : <p>Создайте игровой профиль и выберите версию Minecraft.</p>}
          <div className="shell-hero__actions">
            {activeProfile ? <>
              <button type="button" className="shell-button shell-button--primary" onClick={() => navigate(routes.launch)}><Play size={16} aria-hidden="true" />Играть</button>
              <button type="button" className="shell-button shell-button--hero" onClick={() => navigate(routes.edit)}><Pencil size={15} aria-hidden="true" />Изменить</button>
              <button type="button" className="shell-button shell-button--hero" onClick={() => navigate(routes.profiles)}>Другой профиль<ChevronRight size={15} aria-hidden="true" /></button>
            </> : null}
            <button type="button" className={`shell-button ${activeProfile ? 'shell-button--hero' : 'shell-button--primary'}`}
              onClick={() => navigate(routes.versions)}>Скачать Minecraft</button>
            {account.kind === 'guest' && <button type="button" className="shell-button shell-button--hero"
              onClick={() => navigate(routes.account)}>Вход Microsoft</button>}
          </div>
        </div>
      </section>,
      activity: <section>
        <div className="shell-subhead"><h2>Последняя активность</h2><button type="button" title="Открыть активность" aria-label="Открыть активность"
          className="shell-icon-button" onClick={() => navigate(routes.activity)}><ArrowRight size={17} aria-hidden="true" /></button></div>
        <UserActivity activeProfile={activeProfile} recentWorld={worlds?.[0]} />
      </section>,
      news: <section>
        <div className="shell-subhead"><h2>Новости</h2><button type="button" title="Открыть новости" aria-label="Открыть новости"
          className="shell-icon-button" onClick={() => navigate(routes.news)}><ArrowRight size={17} aria-hidden="true" /></button></div>
        <News />
      </section>,
      worlds: <RecentWorlds worlds={worlds} open={() => navigate({ section: 'worlds', action: 'recent' })} />,
      actions: <section className="shell-quick">
        <div className="shell-subhead"><h2>Быстрые действия</h2></div>
        <div>{quickActions.map(({ name, icon: Icon, action }) => <button key={name} type="button" className="shell-button" onClick={action}>
          <Icon size={16} strokeWidth={1.7} aria-hidden="true" />{name}
        </button>)}</div>
      </section>,
    }} />
  </>
}

function ProfileManager({ action, active, profiles, accounts, settings, reduced, navigate, save, select, remove, run, pending }: {
  action: string
  active?: SavedProfile
  profiles: SavedProfile[]
  accounts: Account[]
  settings: Settings
  reduced: boolean
  navigate: Navigate
  save: LauncherShellProps['saveProfile']
  select: LauncherShellProps['selectProfile']
  remove: LauncherShellProps['deleteProfile']
  run: RunOperation
  pending: boolean
}) {
  const edit = action === 'edit' ? active : undefined
  const [profile, setProfile] = useState<Profile>(() => edit ? { ...edit } : { ...defaultProfile })
  const [deleting, setDeleting] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [filter, setFilter] = useState('active')
  const [notice, setNotice] = useState('')

  if (action === 'new' || action === 'edit') {
      return <ProfileEditor profile={profile} setProfile={setProfile} accounts={accounts} manualJava={`Java ${settings.javaVersion}`} reduced={reduced} pending={pending}
        title={edit ? 'Редактировать профиль' : 'Создать профиль'}
        submitLabel={edit ? 'Сохранить профиль' : 'Создать профиль'} onCancel={() => navigate(routes.profiles)}
        onSubmit={() => { if (!pending) void run(() => save(edit?.id ?? null, { ...profile, name: profile.name.trim() })).then((ok) => { if (ok) navigate(routes.profiles) }) }} />
  }

  if (action === 'import') return <>
    <SectionHeading title="Импорт профиля" />
    <div className="shell-inline">
      <button type="button" className="shell-button shell-button--primary" disabled={!desktop.available || pending} onClick={() =>
        void run(async () => { if (await desktop.importProfile()) navigate(routes.profiles) })}>Открыть профиль eekrCraft</button>
      <button type="button" className="shell-button" onClick={() => navigate({ section: 'packs', action: 'import' })}>Импортировать .mrpack</button>
    </div>
    <MigrationPanel onImported={() => navigate(routes.profiles)} />
  </>

  const items = profiles.filter((item) => (filter === 'archived' ? item.archived : !item.archived && (filter === 'active' || item.favorite))
    && [item.name, item.minecraft, item.loader, item.category].join(' ').toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()))
  const nativeAction = (operation: () => Promise<string | void>) => {
    setNotice('')
    void run(async () => { const result = await operation(); if (result) setNotice(result) })
  }
  return <>
    <SectionHeading title="Игровые профили" description="Выберите настройки для разных миров или сборок.">
      <button type="button" className="shell-button shell-button--primary" onClick={() => navigate(routes.create)}><Plus size={16} aria-hidden="true" />Создать профиль</button>
    </SectionHeading>
    <div className="shell-inline">
      <label className="control-field"><span>Поиск в профилях</span><input value={query} onChange={(event) => setQuery(event.target.value)} /></label>
      <label className="control-field"><span>Показать</span><select value={filter} onChange={(event) => setFilter(event.target.value)}>
        <option value="active">Активные</option><option value="favorite">Избранные</option><option value="archived">Архив</option>
      </select></label>
      <button type="button" className="shell-button" onClick={() => navigate(routes.importProfile)}>Импорт профиля</button>
    </div>
    {notice && <p role="status" className="shell-note">{notice}</p>}
    {items.length ? <div className="shell-list">
      {items.map((candidate) => <div key={candidate.id} data-selected={candidate.id === active?.id || undefined}>
        <Box size={18} aria-hidden="true" />
        <span><strong>{candidate.name}</strong><small>Minecraft {candidate.minecraft} · {candidate.loader}
          {candidate.category ? ` · ${candidate.category}` : ''}</small></span>
        <div className="shell-inline">
          {deleting === candidate.id ? <>
            <span className="shell-note">Удалить запись? Миры и игровые файлы сохранятся.</span>
            <button type="button" className="shell-button" disabled={pending} onClick={() => {
              void run(() => remove(candidate.id)).then((ok) => { if (ok) setDeleting(null) })
            }}>Удалить</button>
            <button type="button" className="shell-icon-button" aria-label="Отменить удаление" onClick={() => setDeleting(null)}><X size={16} aria-hidden="true" /></button>
          </> : <>
            {candidate.archived ? <button type="button" className="shell-button" disabled={pending} onClick={() =>
              nativeAction(async () => { await desktop.archiveProfile(candidate.id, false); return 'Профиль восстановлен.' })}>Восстановить</button>
              : <><button type="button" className="shell-button" disabled={pending || candidate.id === active?.id} onClick={() => void run(() => select(candidate.id))}>
              {candidate.id === active?.id ? <><Check size={15} aria-hidden="true" />Выбран</> : 'Выбрать'}
            </button>
            <button type="button" className="shell-icon-button" title="Изменить профиль" aria-label={`Изменить ${candidate.name}`} disabled={pending}
              onClick={() => {
                if (candidate.id === active?.id) navigate(routes.edit)
                else void run(() => select(candidate.id)).then((ok) => { if (ok) navigate(routes.edit) })
              }}><Pencil size={15} aria-hidden="true" /></button>
            {desktop.available && <details>
              <summary>Ещё</summary>
              <div className="shell-inline">
                <button type="button" className="shell-button" disabled={pending}
                  onClick={() => nativeAction(async () => { await desktop.archiveProfile(candidate.id, true); return 'Профиль в архиве.' })}>В архив</button>
                <button type="button" className="shell-button" disabled={pending}
                  onClick={() => nativeAction(async () => { await desktop.duplicateProfile(candidate.id, `${candidate.name.slice(0, 27)} · копия`); return 'Настройки скопированы в новый профиль.' })}>Копировать настройки</button>
                <button type="button" className="shell-button" disabled={pending}
                  onClick={() => nativeAction(async () => { if (await desktop.exportProfile(candidate.id)) return 'Настройки профиля экспортированы.' })}>Экспорт</button>
                <button type="button" className="shell-button" disabled={pending}
                  onClick={() => nativeAction(async () => `Создан ярлык ${await gameApi.shortcut(candidate.id)}`)}>Ярлык запуска</button>
              </div>
            </details>}</>}
            <button type="button" className="shell-icon-button" title="Удалить профиль" aria-label={`Удалить ${candidate.name}`} disabled={pending}
              onClick={() => setDeleting(candidate.id)}><Trash2 size={16} aria-hidden="true" /></button>
          </>}
        </div>
      </div>)}
    </div> : <p className="shell-empty"><Gamepad2 size={23} strokeWidth={1.5} aria-hidden="true" />Профилей с таким фильтром пока нет.</p>}
  </>
}

export function LauncherShell({ account, accounts, microsoftLoginAvailable, game, settings, savedPaths, updateSettings, reduced, resetFirstRun, profiles, selectedProfileId,
  saveProfile, selectProfile, deleteProfile, openGameFolder, version }: LauncherShellProps) {
  const navigation = useNavigationController()
  const { route, navigate, back, direction, previous } = navigation
  const activeProfile = profiles.find(({ id }) => id === selectedProfileId)
  const gameAccount = activeProfile?.accountId ? accounts.find(({ id }) => id === activeProfile.accountId) : account
  const launchProfile = game.active ? game.target ?? activeProfile : activeProfile
  const launchAccount = launchProfile?.accountId ? accounts.find(({ id }) => id === launchProfile.accountId) : account
  const inventory = useGameInventory(savedPaths ?? settings.paths, selectedProfileId, activeProfile?.lastPlayedAt)
  const updates = useUpdateCenter(settings)
  const [operationError, setOperationError] = useState('')
  const [pending, setPending] = useState(false)
  const operating = useRef(false)
  const surface = useRef<HTMLDivElement>(null)
  const pageKey = `${route.section}/${route.action}`
  const aspect = settings.animation / 100
  const motionDistance = reduced ? 0 : 11 + 12 * aspect

  const run: RunOperation = async (operation) => {
    if (operating.current) return false
    operating.current = true
    setPending(true)
    setOperationError('')
    try {
      await operation()
      return true
    } catch (error) {
      setOperationError(error instanceof Error ? error.message : String(error))
      return false
    } finally {
      operating.current = false
      setPending(false)
    }
  }
  const openFolder = () => { void run(openGameFolder) }
  const settingsCategory = settingsCategories.find((category) => category === route.action)

  useEffect(() => { surface.current?.scrollTo(0, 0) }, [pageKey])
  useEffect(() => {
    if (!desktop.available) return
    let active = true
    const subscription = gameApi.forwardQuick(() => {
      void gameApi.quickProfile().then((id) => {
        const requested = profiles.find((profile) => profile.id === id && !profile.archived)
        if (requested && active) {
          navigate(routes.launch)
          void game.operation(requested, true)
        } else if (active && id) {
          setOperationError('Профиль из ярлыка не найден или находится в архиве.')
        }
      }, () => undefined)
    })
    return () => { active = false; void subscription.then((unsubscribe) => unsubscribe(), () => undefined) }
  }, [game.operation, navigate, profiles])

  let page: ReactNode
  switch (route.section) {
    case 'home':
      page = route.action === 'news' ? <><SectionHeading title="Новости" /><News /></>
        : route.action === 'activity' ? <><SectionHeading title="Последняя активность" />
          <UserActivity activeProfile={activeProfile} recentWorld={inventory.data?.worlds[0]} /></>
          : <Home account={account} activeProfile={activeProfile} modCount={inventory.data?.modFiles.length}
            preferences={settings.home} worlds={inventory.data?.worlds} navigate={navigate} openGameFolder={openFolder} />
      break
    case 'play':
      page = route.action === 'launch'
        ? <GamePanel profile={launchProfile} account={launchAccount} game={game}
          onAccount={() => navigate(routes.account)} onVersions={() => navigate(routes.versions)} />
        : route.action === 'version' ? <VersionDownloads busy={pending || game.active} install={(minecraft, loader, loaderVersion) => {
          void run(async () => {
            const existing = profiles.find((item) => !item.archived && item.minecraft === minecraft &&
              item.loader === loader && item.loaderVersion === loaderVersion &&
              (item.id === selectedProfileId || item.source === 'Каталог Minecraft'))
            const profile = existing ?? await desktop.createDownloadProfile(minecraft, loader, loaderVersion)
            if (existing && existing.id !== selectedProfileId) await selectProfile(existing.id)
            navigate(routes.launch)
            void game.operation(profile, false)
          })
        }} />
        : route.action === 'doctor' ? <DoctorPanel key={activeProfile?.id} profile={activeProfile} openFolder={openFolder}
          busy={game.active} javaSettings={() => navigate({ section: 'settings', action: 'runtime' })}
          repair={() => { if (activeProfile) { navigate(routes.launch); void game.operation(activeProfile, false) } }} />
        : route.action === 'optimize' ? <OptimizePanel key={activeProfile?.id} profile={activeProfile}
          save={(profile) => activeProfile ? saveProfile(activeProfile.id, profile) : Promise.reject('Выберите профиль.')}
          openMods={() => navigate({ section: 'mods', action: 'optimized' })} />
        : <ProfileManager key={pageKey} action={route.action} active={activeProfile} profiles={profiles} accounts={accounts} settings={settings} reduced={reduced}
        navigate={navigate} save={saveProfile} select={selectProfile} remove={deleteProfile} run={run} pending={pending} />
      break
    case 'packs':
      page = route.action === 'studio'
        ? <StudioPanel key={activeProfile?.id} profile={activeProfile} />
        : route.action === 'create'
        ? <><SectionHeading title="Создать сборку" /><p>Создайте игровой профиль, добавьте моды и экспортируйте сборку.</p>
          <div className="shell-inline"><button type="button" className="shell-button" onClick={() => navigate(routes.create)}>Создать профиль</button>
            <button type="button" className="shell-button" onClick={() => navigate(routes.modCatalog)}>Выбрать моды</button>
            <button type="button" className="shell-button" onClick={() => navigate({ section: 'packs', action: 'library' })}>Экспортировать .mrpack</button></div></>
        : <DiscoverCatalog kind="modpack" action={route.action} profile={activeProfile} />
      break
    case 'mods': case 'shaders': case 'resources':
      page = <>
        <DiscoverCatalog kind={route.section === 'mods' ? 'mod' : route.section === 'shaders' ? 'shader' : 'resourcepack'}
          action={route.action} profile={activeProfile} />
        {route.section === 'mods' && route.action === 'installed' && inventory.available && <InstalledMods inventory={inventory} />}
      </>
      break
    case 'worlds':
      page = route.action === 'backups'
        ? <VaultPanel key={activeProfile?.id} profile={activeProfile} worlds={inventory.data?.worlds ?? []} refresh={inventory.refresh} />
        : <WorldManager action={route.action} openFolder={openFolder} inventory={inventory} />
      break
    case 'servers':
      page = <ServerManager action={route.action} navigate={navigate} servers={settings.servers}
        save={(servers) => updateSettings({ servers })} />
      break
    case 'downloads':
      page = <><SectionHeading title="Загрузки" />
        <button type="button" className="shell-button shell-button--primary" onClick={() => navigate(routes.versions)}>Скачать версию Minecraft</button>
        {game.progress && <section className="game-panel">
          <div className="shell-inline"><h2>Minecraft и Java</h2>
            <button type="button" className="shell-button" onClick={() => navigate(routes.launch)}>Открыть операцию</button>
          </div>
          <p role="status">{game.progress.message}</p>
          {game.active && game.progress.total > 0 && <progress max={game.progress.total}
            value={game.progress.completed} aria-label="Ход подготовки Minecraft" />}
          {game.error && <p role="alert">{game.error}</p>}
        </section>}
        <DiscoverTransfers />
      </>
      break
    case 'settings':
      page = <SettingsManager settings={settings} update={updateSettings} reduced={reduced} initialCategory={settingsCategory}
        account={account} accounts={accounts} microsoftLoginAvailable={microsoftLoginAvailable}
        updates={updates} resetFirstRun={resetFirstRun} launchActive={game.active} />
      break
  }

  return <main className="launcher-shell" data-section={route.section} data-reduced={reduced || undefined}
    style={{ '--rail-scale': settings.home.sidebar / 100, '--live-panel-opacity': settings.wallpaper.panelOpacity + '%' } as CSSProperties}>
    <LiveWallpaper settings={settings} active={route.section === 'home' && !reduced && !game.active} />
    <DynamicWaveNavigation route={route} navigate={navigate} reduced={reduced} intensity={aspect} version={version} preferences={settings.home} />
    <div className="launcher-shell__main">
      <header className="launcher-shell__header" data-tauri-drag-region>
        {previous.length > 0 && <button type="button" className="shell-icon-button" title="Назад" aria-label="Назад" onClick={back}><ArrowLeft size={17} aria-hidden="true" /></button>}
        <span className="launcher-shell__breadcrumb" data-tauri-drag-region aria-hidden="true">
          {sections[route.section].title}<ChevronRight size={12} />{routeTitle(route)}
        </span>
        <div className="launcher-shell__drag" data-tauri-drag-region />
        <LauncherCommandMenu recent={settings.commandHistory}
          remember={(id) => updateSettings({ commandHistory: [id, ...settings.commandHistory.filter((item) => item !== id)].slice(0, 8) })}
          profileName={activeProfile?.name} openGameFolder={inventory.available ? openFolder : undefined} navigate={navigate}
          launchLast={activeProfile && gameAccount?.kind === 'microsoft' ? () => {
            navigate(routes.launch)
            void game.operation(activeProfile, true)
          } : undefined} />
        <AccountManager account={account} accounts={accounts} navigate={navigate}
          select={(id) => { void run(() => desktop.selectAccount(id)) }}
          updateVersion={settings.integrations.updateAlerts ? updates.candidate?.version : undefined} />
      </header>
      {operationError && <div className="shell-status" role="alert">
        <span>{operationError}</span><button type="button" className="shell-icon-button" aria-label="Закрыть сообщение"
          onClick={() => setOperationError('')}><X size={17} aria-hidden="true" /></button>
      </div>}
      {updates.inventory?.upgraded && !updates.seen && <div className="shell-status" role="status">
        <button type="button" className="shell-button" onClick={() => {
          updates.acknowledge()
          navigate({ section: 'settings', action: 'updates' })
        }}>Что нового в {updates.inventory.version}?</button>
        <button type="button" className="shell-icon-button" aria-label="Закрыть сообщение" onClick={updates.acknowledge}><X size={17} /></button>
      </div>}
      <div className="launcher-shell__surface" ref={surface}>
        <AnimatePresence mode="wait" initial={false} custom={direction}>
          <motion.div key={pageKey} className="launcher-shell__page" custom={direction}
            variants={{ enter: (step: number) => ({ opacity: 0, x: motionDistance * step }),
              show: { x: 0, opacity: 1 }, exit: (step: number) => ({ opacity: 0, x: -motionDistance * step }) }}
            initial="enter" animate="show" exit="exit" transition={{ duration: reduced ? .08 : .19 + aspect * .095, ease: glide }}>
            <Suspense fallback={<p role="status">Открываем раздел…</p>}>{page}</Suspense>
          </motion.div>
        </AnimatePresence>
      </div>
    </div>
  </main>
}
