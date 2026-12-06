import { Download, Package, Search } from 'lucide-react'
import { useEffect, useState } from 'react'
import { desktop } from './desktop'
import type { MinecraftVersionKind, MinecraftVersionManifest } from './desktop'
import type { Loader } from './onboarding'
import { errorMessage } from './useWorkspace'

const kinds: Record<MinecraftVersionKind, string> = {
  release: 'Релизы', snapshot: 'Снапшоты', old_beta: 'Старые Beta', old_alpha: 'Старые Alpha',
}
const loaders: Loader[] = ['Vanilla', 'Fabric', 'Forge', 'NeoForge', 'Quilt']

export function VersionDownloads({ busy, install }: {
  busy: boolean
  install: (minecraft: string, loader: Loader, loaderVersion: string) => void
}) {
  const [catalog, setCatalog] = useState<MinecraftVersionManifest>()
  const [attempt, setAttempt] = useState(0)
  const [failure, setFailure] = useState('')
  const [kind, setKind] = useState<MinecraftVersionKind>('release')
  const [query, setQuery] = useState('')
  const [chosen, setChosen] = useState('')
  const [loader, setLoader] = useState<Loader>('Vanilla')
  const [loaderVersion, setLoaderVersion] = useState('')
  const [compatible, setCompatible] = useState<{ key: string; versions: string[]; error: string }>()
  const [loaderAttempt, setLoaderAttempt] = useState(0)
  useEffect(() => {
    if (!desktop.available) return
    let active = true
    void desktop.minecraftVersions().then(
      (manifest) => { if (active) setCatalog(manifest) },
      (error: unknown) => { if (active) setFailure(errorMessage(error)) },
    )
    return () => { active = false }
  }, [attempt])
  const matches = catalog?.versions.filter((version) => version.type === kind && version.id.toLowerCase().includes(query.trim().toLowerCase())) ?? []
  const latest = kind === 'release' ? catalog?.latest.release : kind === 'snapshot' ? catalog?.latest.snapshot : undefined
  const selected = matches.find((item) => item.id === chosen) ?? matches.find((item) => item.id === latest) ?? matches[0]
  const minecraft = selected?.id
  const key = `${loader}/${minecraft ?? ''}/${loaderAttempt}`
  useEffect(() => {
    if (!minecraft || loader === 'Vanilla' || !desktop.available) return
    let active = true
    void desktop.minecraftLoaderVersions(loader, minecraft).then(
      (versions) => { if (active) setCompatible({ key, versions, error: '' }) },
      (error: unknown) => { if (active) setCompatible({ key, versions: [], error: errorMessage(error) }) },
    )
    return () => { active = false }
  }, [loader, minecraft, key])
  const options = compatible?.key === key ? compatible : undefined
  const downloadVersion = loader === 'Vanilla' ? '' : options?.versions.includes(loaderVersion) ? loaderVersion : options?.versions[0]
  return <section className="game-panel version-downloads">
    <h1 className="shell-greeting">Скачать Minecraft</h1>
    <p>Выберите версию Java Edition. Лаунчер сам подготовит профиль, Java и файлы игры.</p>
    {!desktop.available && <p>Скачивание доступно в приложении eekrCraft для Windows.</p>}
    {desktop.available && !catalog && !failure && <p role="status">Получаем список версий Mojang…</p>}
    {failure && <div role="alert" className="game-panel"><p>Список версий недоступен. {failure}</p>
      <button className="shell-button" type="button" onClick={() => { setFailure(''); setAttempt((value) => value + 1) }}>Повторить</button>
    </div>}
    {catalog && <>
      {catalog.cached && <p className="shell-note">Показываем сохранённый список. Для недостающих файлов понадобится интернет.</p>}
      <div className="version-downloads__filters">
        <label className="control-field"><span>Тип версии</span><select value={kind}
          onChange={(event) => { setKind(event.target.value as MinecraftVersionKind); setChosen(''); setQuery('') }}>
          {Object.entries(kinds).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
        </select></label>
        <label className="control-field"><span><Search size={14} /> Поиск по номеру</span>
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Например, 1.21.1" />
        </label>
        <label className="control-field"><span>Версия Minecraft</span><select disabled={!selected} value={minecraft ?? ''}
          onChange={(event) => { setChosen(event.target.value); setLoaderVersion('') }}>
          {!selected && <option value="">Версии не найдены</option>}
          {matches.map((version) => <option key={version.id} value={version.id}>{version.id}{version.id === latest ? ' · последняя' : ''}</option>)}
        </select></label>
      </div>
      <div className="version-downloads__filters">
        <label className="control-field"><span><Package size={14} /> Загрузчик модов</span>
          <select value={loader} onChange={(event) => { setLoader(event.target.value as Loader); setLoaderVersion('') }}>
            {loaders.map((item) => <option key={item} value={item}>{item === 'Vanilla' ? 'Vanilla · обычный Minecraft' : item}</option>)}
          </select>
        </label>
        {loader !== 'Vanilla' && minecraft && <label className="control-field"><span>Версия загрузчика</span>
          <select disabled={!options?.versions.length} value={downloadVersion ?? ''} onChange={(event) => setLoaderVersion(event.target.value)}>
            {!options?.versions.length && <option value="">{options ? 'Совместимых версий нет' : 'Проверяем совместимость…'}</option>}
            {options?.versions.map((version) => <option key={version} value={version}>{version}</option>)}
          </select>
        </label>}
      </div>
      {options?.error && <div className="shell-inline"><p role="alert">{options.error}</p>
        <button className="shell-button" type="button" onClick={() => setLoaderAttempt((value) => value + 1)}>Проверить ещё раз</button></div>}
      <div className="shell-inline">
        <button type="button" className="shell-button shell-button--primary"
          disabled={busy || !minecraft || downloadVersion === undefined}
          onClick={() => { if (minecraft && downloadVersion !== undefined) install(minecraft, loader, downloadVersion) }}>
          <Download size={17} /> {minecraft ? `Скачать Minecraft ${minecraft}` : 'Скачать Minecraft'}
        </button>
        <span className="shell-note">Скачивание доступно гостю.</span>
      </div>
    </>}
  </section>
}
