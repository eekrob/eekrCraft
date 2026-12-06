import { isTauri } from '@tauri-apps/api/core'
import { Archive, ArrowLeft, ChevronLeft, ChevronRight, Download, ExternalLink, Heart, Layers3, Search } from 'lucide-react'
import { useEffect, useState } from 'react'
import ReactMarkdown from 'react-markdown'
import type { LocalProfile } from './desktop'
import { discoverApi, transferFraction } from './discoverApi'
import type {
  DiscoverKind, DiscoverLibrary, DiscoverSort, InstallPlan, InstalledProject, ProjectHit, ProjectPage,
  ProjectVersion, RecentProject, TransferProgress,
} from './discoverApi'
import './discover.css'

const kinds: Record<DiscoverKind, string> = {
  mod: 'Моды', modpack: 'Сборки', shader: 'Шейдеры', resourcepack: 'Ресурспаки', datapack: 'Датапаки',
}
const loaders = ['Fabric', 'Forge', 'NeoForge', 'Quilt']
const sortLabels: Record<DiscoverSort, string> = {
  relevance: 'Релевантность', follows: 'Популярность', downloads: 'Загрузки', newest: 'Новые', updated: 'Недавно обновлённые',
}
const collections = {
  popular: 'Популярные', new: 'Новые', updated: 'Обновлённые',
  recommended: 'Для профиля', optimized: 'Оптимизация',
  installed: 'Установленные', favorites: 'Избранное', history: 'История',
} as const
type Collection = keyof typeof collections
const formatNumber = new Intl.NumberFormat('ru', { notation: 'compact' })
const emptyLibrary: DiscoverLibrary = { favorites: [], history: [], installed: [], worlds: [], update_exclusions: [] }

function message(error: unknown) {
  return error instanceof Error ? error.message : String(error)
}

function https(source: string | null | undefined) {
  if (!source) return null
  try {
    const url = new URL(source)
    return url.protocol === 'https:' && !url.username && !url.password ? url.href : null
  } catch {
    return null
  }
}

function Image({ url, alt = '', className = '' }: { url: string; alt?: string; className?: string }) {
  const [objectUrl, setObjectUrl] = useState('')
  useEffect(() => {
    let active = true
    let rendered = ''
    setObjectUrl('')
    void discoverApi.image(url).then((bytes) => {
      if (!active) return
      rendered = URL.createObjectURL(new Blob([Array.isArray(bytes) ? new Uint8Array(bytes) : bytes]))
      setObjectUrl(rendered)
    }).catch(() => undefined)
    return () => {
      active = false
      if (rendered) URL.revokeObjectURL(rendered)
    }
  }, [url])
  return objectUrl ? <img src={objectUrl} alt={alt} className={className} loading="lazy" />
    : <span className={className} aria-hidden="true"><Layers3 size={21} /></span>
}

function Icon({ url }: { url: string | null }) {
  return url ? <Image url={url} className="discover-icon" />
    : <span className="discover-icon" aria-hidden="true"><Layers3 size={21} /></span>
}

function External({ url, children, onError }: { url: string | null; children: React.ReactNode; onError: (error: unknown) => void }) {
  const safe = https(url)
  return safe ? <button type="button" className="discover-link" onClick={() => { void discoverApi.openLink(safe).catch(onError) }}>
    {children}<ExternalLink size={13} aria-hidden="true" />
  </button> : <>{children}</>
}

function Markdown({ source, onError }: { source: string; onError: (error: unknown) => void }) {
  return <div className="discover-markdown"><ReactMarkdown skipHtml components={{
    a: ({ href, children }) => <External url={href ?? null} onError={onError}>{children}</External>,
    img: ({ alt }) => alt ? <span>{alt}</span> : null,
  }}>{source}</ReactMarkdown></div>
}

function ProjectCard({ item, kind, installed, favorite, onOpen, onFavorite, onInstall }: {
  item: ProjectHit
  kind: DiscoverKind
  installed: boolean
  favorite: boolean
  onOpen: () => void
  onFavorite: () => void
  onInstall: (() => void) | null
}) {
  return <article className="discover-card">
    <div className="discover-card__heading">
      <Icon url={item.icon_url} />
      <div><button type="button" className="discover-card__title" onClick={onOpen}>{item.title}</button><small>{item.author} · {formatNumber.format(item.downloads)} загрузок</small></div>
      <button type="button" className="discover-icon-button" aria-label={favorite ? 'Убрать из избранного' : 'В избранное'} aria-pressed={favorite} onClick={onFavorite}>
        <Heart size={17} fill={favorite ? 'currentColor' : 'none'} aria-hidden="true" />
      </button>
    </div>
    <p>{item.description}</p>
    <div className="discover-tags">{item.versions.slice(0, 3).map((tag) => <span key={tag}>{tag}</span>)}
      {item.categories.slice(0, 4).map((tag) => <span key={tag}>{tag}</span>)}</div>
    <div className="discover-card__actions">
      <button type="button" className="shell-button" onClick={onOpen}>{installed ? 'Открыть версии' : 'Подробнее'}</button>
      {onInstall && !installed && <button type="button" className="shell-button shell-button--primary" onClick={onInstall}>
        <Download size={15} aria-hidden="true" />{kind === 'modpack' || kind === 'datapack' ? 'Выбрать версию' : 'Установить'}
      </button>}
      {installed && <small>В профиле</small>}
    </div>
  </article>
}

function nativeKind(kind: DiscoverKind, entry: ProjectVersion, profile: LocalProfile | null | undefined) {
  if (kind === 'modpack') return true
  if (!profile || !entry.game_versions.includes(profile.minecraft)) return false
  if (kind === 'mod') return entry.loaders.includes(profile.loader.toLowerCase())
  if (kind === 'datapack') return entry.loaders.includes('datapack')
  if (kind === 'shader') return entry.loaders.some((loader) => ['iris', 'optifine', 'vanilla'].includes(loader))
  return true
}

function targetWorld(entry: InstalledProject) {
  return entry.path.startsWith('saves/') ? entry.path.split('/')[1] : null
}

function TransferStatus({ progress, cancel }: { progress: TransferProgress | null; cancel: () => void }) {
  return <div className="discover-transfer" role="status" aria-live="polite">
    <span>{progress?.file ?? 'Подготовка установки…'}</span>
    <progress max={1} value={transferFraction(progress)} aria-label="Ход установки Modrinth" />
    <button type="button" className="shell-button" onClick={cancel}>Отменить</button>
  </div>
}

export function DiscoverCatalog({ profile, kind: initialKind = 'mod', action = 'catalog' }: {
  profile?: LocalProfile | null
  kind?: DiscoverKind
  action?: string
}) {
  const native = isTauri()
  const [kind, setKind] = useState(initialKind)
  const [collection, setCollection] = useState<Collection>(() => action === 'installed' || action === 'updates' ? 'installed' : action === 'optimized' ? 'optimized' : 'popular')
  const [queryInput, setQueryInput] = useState('')
  const [query, setQuery] = useState('')
  const [minecraft, setMinecraft] = useState('')
  const [loader, setLoader] = useState('')
  const [category, setCategory] = useState('')
  const [environment, setEnvironment] = useState('')
  const [license, setLicense] = useState('')
  const [sort, setSort] = useState<DiscoverSort>('downloads')
  const [offset, setOffset] = useState(0)
  const [page, setPage] = useState<{ hits: ProjectHit[]; total_hits: number; offset: number; limit: number } | null>(null)
  const [library, setLibrary] = useState<DiscoverLibrary>(emptyLibrary)
  const [selected, setSelected] = useState<RecentProject | null>(null)
  const [detail, setDetail] = useState<ProjectPage | null>(null)
  const [version, setVersion] = useState('')
  const [compatibleOnly, setCompatibleOnly] = useState(false)
  const [world, setWorld] = useState('')
  const [includeOptional, setIncludeOptional] = useState(false)
  const [plan, setPlan] = useState<InstallPlan | null>(null)
  const [jobId, setJobId] = useState('')
  const [progress, setProgress] = useState<TransferProgress | null>(null)
  const [loading, setLoading] = useState(false)
  const [checkingUpdates, setCheckingUpdates] = useState(false)
  const [updates, setUpdates] = useState<Record<string, ProjectVersion>>({})
  const [confirmBulk, setConfirmBulk] = useState(false)
  const [preparing, setPreparing] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const [refresh, setRefresh] = useState(0)
  const profileId = profile?.id ?? null
  const packView = initialKind === 'modpack' && (action === 'library' || action === 'import')

  useEffect(() => {
    setKind(initialKind)
    setCollection(action === 'installed' || action === 'updates' ? 'installed' : action === 'optimized' ? 'optimized' : 'popular')
    setSelected(null)
    setOffset(0)
    setPlan(null)
  }, [initialKind, action])

  useEffect(() => {
    const timeout = window.setTimeout(() => {
      setQuery(queryInput.trim())
      setOffset(0)
    }, 330)
    return () => window.clearTimeout(timeout)
  }, [queryInput])

  useEffect(() => {
    if (!native) return
    let active = true
    void discoverApi.library(profileId).then((value) => {
      if (active) setLibrary(value)
    }).catch((failure) => {
      if (active) setError(message(failure))
    })
    return () => { active = false }
  }, [profileId, refresh, native])

  const localCollection = collection === 'installed' || collection === 'favorites' || collection === 'history'
  const profileVersion = profile?.minecraft ?? null
  const profileLoader = profile?.loader.toLowerCase() ?? null

  useEffect(() => {
    if (!native || packView || selected || localCollection) return
    let active = true
    setError('')
    setLoading(true)
    setPage(null)
    void discoverApi.search({
      kind,
      query,
      minecraft: collection === 'recommended' ? profileVersion : minecraft.trim() || null,
      loader: collection === 'recommended' && (kind === 'mod' || kind === 'modpack')
        ? loaders.some((loader) => loader.toLowerCase() === profileLoader) ? profileLoader : null
        : loader || null,
      category: collection === 'optimized' ? 'optimization' : category.trim() || null,
      environment: environment || null,
      license: license.trim() || null,
      sort,
      offset,
    }).then((result) => {
      if (active) setPage(result)
    }).catch((failure) => {
      if (active) {
        setPage(null)
        setError(message(failure))
      }
    }).finally(() => { if (active) setLoading(false) })
    return () => { active = false }
  }, [kind, query, minecraft, loader, category, environment, license, sort, offset, collection, localCollection,
    profileVersion, profileLoader, refresh, native, packView, selected])

  useEffect(() => {
    setPlan(null)
    setWorld('')
    setUpdates({})
    setConfirmBulk(false)
  }, [profileId])

  useEffect(() => {
    if (!native || !selected) return
    let active = true
    setDetail(null)
    setVersion('')
    setLoading(true)
    setError('')
    void discoverApi.project(selected.id, selected.kind).then((result) => {
      if (active) {
        setDetail(result)
        const preferred = result.versions.filter((entry) => nativeKind(selected.kind, entry, profile))
        setVersion((preferred.find((entry) => entry.version_type === 'release') ?? preferred[0] ?? result.versions[0])?.id ?? '')
      }
    }).catch((failure) => {
      if (active) setError(message(failure))
    }).finally(() => { if (active) setLoading(false) })
    return () => { active = false }
  }, [selected, native, profile])

  const saveError = (failure: unknown) => setError(message(failure))
  const favorite = (item: RecentProject) => library.favorites.some((value) => value.id === item.id && value.kind === item.kind)
  const refreshLibrary = () => setRefresh((stamp) => stamp + 1)
  const changeFavorite = (item: RecentProject) => { void discoverApi.favorite(item, !favorite(item)).then(refreshLibrary).catch(saveError) }
  const selectProject = (item: RecentProject) => {
    setSelected(item)
    setNotice('')
    setError('')
    setPlan(null)
  }
  const changeCollection = (view: Collection) => {
    setCollection(view)
    setSelected(null)
    setPlan(null)
    setOffset(0)
    setError('')
    setNotice('')
    setSort(view === 'new' ? 'newest' : view === 'updated' ? 'updated' : 'downloads')
    if (view === 'optimized') setKind('mod')
  }
  const prepare = async (item: RecentProject, versionId: string | null = null, targetWorld: string | null = null) => {
    if (!profileId) {
      setError('Создайте или выберите игровой профиль.')
      return
    }
    setPlan(null)
    setPreparing(true)
    setError('')
    setNotice('')
    try {
      setPlan(await discoverApi.plan(profileId, item.id, item.kind, versionId, targetWorld, includeOptional))
    } catch (failure) {
      saveError(failure)
    } finally { setPreparing(false) }
  }
  const runJob = async (worker: (job: { jobId: string; onProgress: (progress: TransferProgress) => void }) => Promise<string | null>) => {
    setError('')
    setNotice('')
    setProgress(null)
    const next = crypto.randomUUID()
    setJobId(next)
    try {
      const result = await worker({ jobId: next, onProgress: setProgress })
      if (result) {
        setNotice(result)
        refreshLibrary()
      }
    } catch (failure) {
      saveError(failure)
    } finally {
      setJobId('')
      setProgress(null)
      setPlan(null)
    }
  }
  const installPack = (id: string, versionId: string) => {
    void runJob(async (job) => {
      const result = await discoverApi.installPack(id, versionId, includeOptional, job)
      return `Сборка «${result}» установлена в отдельный профиль.`
    })
  }
  const importPack = () => {
    void runJob(async (job) => {
      const result = await discoverApi.importPack(includeOptional, job)
      return result ? `Сборка «${result}» импортирована.` : null
    })
  }
  const exportPack = async () => {
    if (!profileId) return
    setPreparing(true)
    setError('')
    try {
      const path = await discoverApi.exportPack(profileId)
      if (path) setNotice(`Сборка сохранена в ${path}`)
    } catch (failure) { saveError(failure) }
    finally { setPreparing(false) }
  }
  const checkUpdates = async () => {
    if (!profileId) return
    setCheckingUpdates(true)
    setConfirmBulk(false)
    setError('')
    try {
      const { entries, failures } = await discoverApi.updates(profileId, kind)
      setUpdates(Object.fromEntries(entries.map(({ path, version }) => [path, version])))
      setNotice(`Доступно обновлений: ${entries.length}.${failures ? ` Не удалось проверить проекты: ${failures}.` : ''}`)
    } catch (failure) { saveError(failure)
    } finally { setCheckingUpdates(false) }
  }
  const busy = preparing || !!jobId
  const installed = library.installed.filter((item) => item.kind === kind)
  const bulkUpdates = installed.filter((item) => updates[item.path] && !library.update_exclusions.includes(item.id))
  const applyBulk = () => {
    if (!profileId || !bulkUpdates.length) return
    setConfirmBulk(false)
    void runJob(async (job) => {
      for (const [index, item] of bulkUpdates.entries()) {
        const next = updates[item.path]
        const plan = await discoverApi.plan(profileId, item.id, item.kind, next.id, targetWorld(item), false)
        const transferId = index === 0 ? job.jobId : crypto.randomUUID()
        setJobId(transferId)
        await discoverApi.install(profileId, plan.id, {
          ...job,
          jobId: transferId,
          onProgress: (progress) => job.onProgress({
            ...progress,
            file: `${item.title} · ${progress.file}`,
            completed: index,
            total: bulkUpdates.length,
          })
        })
        setUpdates((current) => Object.fromEntries(Object.entries(current).filter(([path]) => path !== item.path)))
      }
      return `Обновлено проектов: ${bulkUpdates.length}.`
    })
  }
  const editablePack = action !== 'import' && profileId
  if (!native) return <><div className="shell-section-heading"><div><h1>eekrDiscover</h1></div></div>
    <p className="shell-empty"><Search size={22} aria-hidden="true" />Каталог Modrinth доступен в десктопном приложении.</p></>

  return <section className="discover">
    <div className="shell-section-heading">
      <div><h1>{packView ? action === 'import' ? 'Импорт сборки' : 'Мои сборки' : selected ? selected.title : 'eekrDiscover'}</h1>
        <p>{packView ? 'Формат сборок Modrinth (.mrpack)' : profile ? `${profile.name} · Minecraft ${profile.minecraft} · ${profile.loader}` : 'Каталог Modrinth'}</p></div>
      {selected && <button className="shell-button" type="button" onClick={() => { setSelected(null); setDetail(null); setPlan(null); setError('') }}>
        <ArrowLeft size={16} aria-hidden="true" />Каталог
      </button>}
    </div>
    {notice && <p className="shell-note" role="status">{notice}</p>}
    {error && <p className="discover-error" role="alert">{error}</p>}
    {!!jobId && <TransferStatus progress={progress} cancel={() => { void discoverApi.cancel(jobId).catch(saveError) }} />}
    {preparing && <p className="shell-note" role="status">Подготовка…</p>}
    {plan && profileId && <div className="discover-plan" aria-live="polite">
      <h2>План установки</h2>
      <p>Профиль «{plan.profile}»</p>
      <ul>{plan.files.map((file) => <li key={file.filename}><strong>{file.title} {file.version}</strong> · {file.filename} · {file.already_installed ? 'уже установлен' : `${formatNumber.format(file.size / 1024)} КБ`}</li>)}</ul>
      {!!plan.optional.length && <p>Дополнительные зависимости: {plan.optional.length}. {includeOptional ? 'Включены в план.' : 'Можно включить при выборе версии.'}</p>}
      <div className="shell-inline"><button type="button" className="shell-button shell-button--primary" disabled={busy} onClick={() => {
        void runJob(async (job) => { await discoverApi.install(profileId, plan.id, job); return 'Файлы проверены и установлены.' })
      }}>Подтвердить установку</button>
        <button type="button" className="shell-button" disabled={busy} onClick={() => setPlan(null)}>Закрыть план</button></div>
    </div>}
    {packView ? <div className="discover-detail">
      <label className="shell-check"><input type="checkbox" checked={includeOptional} onChange={(event) => setIncludeOptional(event.target.checked)} />Устанавливать необязательные клиентские файлы</label>
      <div className="shell-inline"><button type="button" className="shell-button shell-button--primary" disabled={busy} onClick={importPack}><Archive size={16} aria-hidden="true" />Открыть .mrpack</button>
        {editablePack && <button type="button" className="shell-button" disabled={busy} onClick={() => { void exportPack() }}>Экспорт активного профиля</button>}</div>
      {editablePack && <p className="shell-note">Экспорт включает ссылки и контрольные суммы установленных файлов Modrinth.</p>}
    </div> : selected ? detail && <div className="discover-detail">
      <div className="discover-detail__meta">
        <Icon url={detail.project.icon_url} />
        <div><p>{detail.project.description}</p>{!!detail.members.length && <small>{detail.members.slice(0, 10).map((member) => member.user.username).join(', ')}</small>}</div>
        <button type="button" className="discover-icon-button" aria-label={favorite(selected) ? 'Убрать из избранного' : 'В избранное'} aria-pressed={favorite(selected)} onClick={() => changeFavorite(selected)}>
          <Heart size={19} fill={favorite(selected) ? 'currentColor' : 'none'} aria-hidden="true" />
        </button>
      </div>
      <div className="discover-tags">{detail.project.loaders.map((item) => <span key={item}>{item}</span>)}</div>
      <div className="discover-links">
        <External url={`https://modrinth.com/${selected.kind}/${encodeURIComponent(detail.project.slug)}`} onError={saveError}>Modrinth</External>
        {detail.project.source_url && <External url={detail.project.source_url} onError={saveError}>Исходный код</External>}
        {detail.project.wiki_url && <External url={detail.project.wiki_url} onError={saveError}>Документация</External>}
        <External url={detail.project.license.url} onError={saveError}>{detail.project.license.name || detail.project.license.id}</External>
        {detail.project.donation_urls?.map(({ url, platform }) => <External key={url} url={url} onError={saveError}>{platform}</External>)}
      </div>
      <VersionChooser detail={detail} kind={selected.kind} profile={profile} version={version}
        setVersion={(value) => { setVersion(value); setPlan(null) }} world={world} setWorld={setWorld} worlds={library.worlds}
        compatibleOnly={compatibleOnly} setCompatibleOnly={setCompatibleOnly}
        includeOptional={includeOptional} setIncludeOptional={(value) => { setIncludeOptional(value); setPlan(null) }}
        onInstall={() => selected.kind === 'modpack' ? installPack(selected.id, version) : void prepare(selected, version, world || null)}
        busy={busy} onError={saveError} />
      <Markdown source={detail.project.body} onError={saveError} />
      {!!detail.project.gallery.length && <div className="discover-gallery">
        {detail.project.gallery.slice(0, 12).map((item) => <figure key={item.url}>
          <Image url={item.url} alt={item.title ?? ''} className="discover-gallery__image" />
          {item.title && <figcaption>{item.title}</figcaption>}</figure>)}
      </div>}
    </div> : <>
      <div className="discover-tabs" aria-label="Тип проектов">{Object.entries(kinds).map(([id, title]) =>
        <button type="button" className="shell-button" key={id} aria-pressed={id === kind} onClick={() => { setKind(id as DiscoverKind); setOffset(0); setPlan(null); setConfirmBulk(false) }}>{title}</button>)}</div>
      <div className="discover-collections" aria-label="Подборки">{Object.entries(collections).map(([id, title]) =>
        <button type="button" className="shell-button" key={id} aria-pressed={id === collection} disabled={id === 'recommended' && !profile}
          onClick={() => changeCollection(id as Collection)}>{title}</button>)}</div>
      {localCollection ? <>
        {collection === 'installed' && <>
          <div className="shell-inline"><button type="button" className="shell-button" onClick={() => { void checkUpdates() }} disabled={!profile || !installed.length || checkingUpdates || busy}>
            {checkingUpdates ? 'Проверяем…' : 'Проверить обновления'}</button>
            {!!bulkUpdates.length && <button type="button" className="shell-button" onClick={() => setConfirmBulk(true)} disabled={checkingUpdates || busy}>Обновить все ({bulkUpdates.length})</button>}
          </div>
          {confirmBulk && <div className="discover-plan">
            <h2>Обновление проектов</h2>
            <ul>{bulkUpdates.map((entry) => <li key={entry.path}>{entry.title} · {entry.version_number} → {updates[entry.path].version_number}</li>)}</ul>
            <div className="shell-inline"><button className="shell-button shell-button--primary" type="button" disabled={busy} onClick={applyBulk}>Подтвердить</button>
              <button className="shell-button" type="button" onClick={() => setConfirmBulk(false)}>Отменить</button></div>
          </div>}
          {installed.length ? <div className="discover-local">{installed.map((entry) => <InstalledRow key={entry.path} entry={entry} latest={updates[entry.path]}
            excluded={library.update_exclusions.includes(entry.id)}
            skip={(excluded) => { if (profileId) void discoverApi.skipUpdate(profileId, entry.id, excluded).then(refreshLibrary).catch(saveError) }}
            busy={busy} open={() => selectProject(entry)} prepare={(id) => void prepare(entry, id, targetWorld(entry))} />)}</div>
            : <p className="shell-empty"><Layers3 size={22} aria-hidden="true" />{profile ? 'В профиле нет проектов, установленных через Modrinth.' : 'Выберите игровой профиль.'}</p>}
        </>}
        {collection !== 'installed' && <RecentList items={library[collection]} open={selectProject} />}
      </> : <>
        <div className="shell-filters discover-filters">
          <label className="shell-search"><Search size={16} aria-hidden="true" /><input value={queryInput} maxLength={150} onChange={(event) => setQueryInput(event.target.value)} placeholder="Найти проекты" aria-label="Поиск Modrinth" /></label>
          <label><span>Сортировка</span><select value={sort} onChange={(event) => { setSort(event.target.value as DiscoverSort); setOffset(0) }}>
            {Object.entries(sortLabels).map(([value, name]) => <option key={value} value={value}>{name}</option>)}</select></label>
          <label><span>Minecraft</span><input value={collection === 'recommended' ? profileVersion ?? '' : minecraft} placeholder="Все версии" maxLength={48} disabled={collection === 'recommended'}
            onChange={(event) => { setMinecraft(event.target.value); setOffset(0) }} /></label>
          <label><span>Загрузчик</span><select value={collection === 'recommended' ? profileLoader ?? '' : loader} disabled={collection === 'recommended'}
            onChange={(event) => { setLoader(event.target.value); setOffset(0) }}><option value="">Любой</option>
            {loaders.map((item) => <option key={item} value={item.toLowerCase()}>{item}</option>)}</select></label>
          <label><span>Категория</span><input value={collection === 'optimized' ? 'optimization' : category} placeholder="Все категории" maxLength={64} disabled={collection === 'optimized'}
            onChange={(event) => { setCategory(event.target.value); setOffset(0) }} /></label>
          <label><span>Среда</span><select value={environment} onChange={(event) => { setEnvironment(event.target.value); setOffset(0) }}><option value="">Любая</option>
            <option value="client">Клиент</option><option value="server">Сервер</option></select></label>
          <label><span>Лицензия</span><input value={license} placeholder="Например, MIT" maxLength={64} onChange={(event) => { setLicense(event.target.value); setOffset(0) }} /></label>
        </div>
        {!!page?.hits.length && <div className="discover-grid" aria-busy={loading}>
          {page.hits.map((hit) => {
            const item = { id: hit.project_id, title: hit.title, kind }
            return <ProjectCard key={hit.project_id} item={hit} kind={kind} installed={installed.some((entry) => entry.id === hit.project_id)} favorite={favorite(item)}
              onOpen={() => selectProject(item)} onFavorite={() => changeFavorite(item)} onInstall={busy || (!profile && kind !== 'modpack') ? null
                : kind === 'modpack' || kind === 'datapack' ? () => selectProject(item) : () => { void prepare(item) }} />
          })}
        </div>}
        {page && !page.hits.length && !loading && <p className="shell-empty"><Search size={22} aria-hidden="true" />По этим условиям ничего нет.</p>}
        {!!page?.hits.length && <div className="discover-pagination">
          <button type="button" className="shell-button" disabled={!page.offset || loading} onClick={() => setOffset(Math.max(0, page.offset - page.limit))}><ChevronLeft size={15} aria-hidden="true" />Назад</button>
          <span>{page.offset + 1}–{page.offset + page.hits.length} из {page.total_hits}</span>
          <button type="button" className="shell-button" disabled={page.offset + page.limit >= Math.min(page.total_hits, 10000) || loading}
            onClick={() => setOffset(page.offset + page.limit)}>Далее<ChevronRight size={15} aria-hidden="true" /></button>
        </div>}
      </>}
    </>}
    {loading && <p className="shell-note" role="status">Загружаем данные Modrinth…</p>}
  </section>
}

function InstalledRow({ entry, latest, excluded, skip, busy, open, prepare }: {
  entry: InstalledProject; latest?: ProjectVersion; excluded: boolean; skip: (excluded: boolean) => void; busy: boolean; open: () => void; prepare: (id: string) => void
}) {
  return <article className="discover-local__row">
    <div><button type="button" className="discover-card__title" onClick={open}>{entry.title}</button><small>{entry.version_number} · {entry.path}</small></div>
    <div className="shell-inline">
      {!!latest && <button type="button" className="shell-button shell-button--primary" disabled={busy} onClick={() => prepare(latest.id)}>Обновить до {latest.version_number}</button>}
      {entry.previous_version && <button type="button" className="shell-button" disabled={busy} onClick={() => { if (entry.previous_version) prepare(entry.previous_version) }}>Предыдущая версия</button>}
      <label className="shell-check"><input type="checkbox" checked={excluded} disabled={busy} onChange={(event) => skip(event.target.checked)} />Пропускать при обновлении всех</label>
    </div>
  </article>
}

function RecentList({ items, open }: { items: RecentProject[]; open: (item: RecentProject) => void }) {
  if (!items.length) return <p className="shell-empty"><Archive size={22} aria-hidden="true" />Здесь пока нет проектов.</p>
  return <div className="discover-local">{items.map((item) => <article className="discover-local__row" key={`${item.kind}/${item.id}`}>
    <button type="button" className="discover-card__title" onClick={() => open(item)}>{item.title}</button>
    <small>{kinds[item.kind]}</small>
  </article>)}</div>
}

function VersionChooser({ detail, kind, profile, version, setVersion, compatibleOnly, setCompatibleOnly, worlds,
  world, setWorld, includeOptional, setIncludeOptional, onInstall, busy, onError }: {
  detail: ProjectPage; kind: DiscoverKind; profile?: LocalProfile | null; version: string; setVersion: (version: string) => void
  compatibleOnly: boolean; setCompatibleOnly: (enabled: boolean) => void; worlds: string[]; world: string; setWorld: (world: string) => void
  includeOptional: boolean; setIncludeOptional: (enabled: boolean) => void; onInstall: () => void; busy: boolean; onError: (error: unknown) => void
}) {
  const selected = detail.versions.find((item) => item.id === version)
  const versions = compatibleOnly ? detail.versions.filter((item) => nativeKind(kind, item, profile)) : detail.versions
  return <section className="discover-version">
    <h2>Версии</h2>
    <div className="shell-filters">
      <label><span>Версия проекта</span><select value={versions.some((item) => item.id === version) ? version : ''}
        onChange={(event) => setVersion(event.target.value)}>
        {!versions.some((item) => item.id === version) && <option value="">Выберите версию</option>}
        {versions.map((item) => <option key={item.id} value={item.id}>{item.version_number} · {item.game_versions.slice(0, 4).join(', ')}{item.version_type === 'release' ? '' : ` · ${item.version_type}`}</option>)}
      </select></label>
      {kind !== 'modpack' && profile && <label className="shell-check"><input type="checkbox" checked={compatibleOnly} onChange={(event) => setCompatibleOnly(event.target.checked)} />Совместимые версии</label>}
      {kind === 'datapack' && <label><span>Мир</span><select value={world} onChange={(event) => setWorld(event.target.value)}><option value="">Выберите мир</option>
        {worlds.map((item) => <option key={item}>{item}</option>)}</select></label>}
    </div>
    <div className="shell-inline"><label className="shell-check"><input type="checkbox" checked={includeOptional} onChange={(event) => setIncludeOptional(event.target.checked)} />
      {kind === 'modpack' ? 'Добавить необязательные файлы' : 'Добавить необязательные зависимости'}</label></div>
    <button type="button" className="shell-button shell-button--primary"
      disabled={busy || !selected || !versions.includes(selected) || !nativeKind(kind, selected, profile) || kind === 'datapack' && !world} onClick={onInstall}>
      <Download size={16} aria-hidden="true" />{kind === 'modpack' ? 'Установить в отдельный профиль' : 'Подготовить установку'}</button>
    {kind !== 'modpack' && selected && !nativeKind(kind, selected, profile) && <p className="shell-note">Выберите совместимый игровой профиль или версию.</p>}
    {selected && <div className="discover-version__details">
      <div className="discover-tags">{selected.loaders.map((item) => <span key={item}>{item}</span>)}
        {selected.game_versions.slice(0, 12).map((item) => <span key={item}>{item}</span>)}</div>
      {!!selected.dependencies.length && <details><summary>Зависимости и несовместимости</summary>
        <ul>{selected.dependencies.map((entry, index) => <li key={index}>
          {entry.dependency_type === 'required' ? 'Обязательная' : entry.dependency_type === 'optional' ? 'Дополнительная' : entry.dependency_type === 'incompatible' ? 'Несовместима' : 'Встроена'}
          {' · '}{entry.file_name || entry.project_id || entry.version_id}
        </li>)}</ul>
      </details>}
      {selected.changelog && <details><summary>История изменений выбранной версии</summary><Markdown source={selected.changelog} onError={onError} /></details>}
    </div>}
  </section>
}
