import { FilePlus, Star, Trash2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { AccountSkin } from './AccountPanel'
import { desktop } from './desktop'
import { Action, Choice } from './JourneyControls'
import type { Account } from './onboarding'
import { SkinPreview } from './SkinPreview'
import { skinApi, useSkinImage } from './skins'
import type { SkinLibrary, SkinModel } from './skins'
import { errorMessage } from './useWorkspace'

export function SkinSettings({ account }: { account: Account }) {
  const guestId = account.kind === 'guest' ? account.id : undefined
  const [library, setLibrary] = useState<SkinLibrary | null>(null)
  const [previewId, setPreviewId] = useState<string | null>(null)
  const [modelOverride, setModelOverride] = useState<SkinModel | null>(null)
  const [filter, setFilter] = useState('all')
  const [removing, setRemoving] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    if (!desktop.available) return
    let active = true
    void skinApi.library(guestId).then(
      (data) => { if (active) setLibrary(data) },
      (failure: unknown) => { if (active) setError(errorMessage(failure)) },
    )
    return () => { active = false }
  }, [guestId])

  const current = library?.items.find((item) => item.id === library.selectedId)
  const preview = library?.items.find((item) => item.id === previewId) ?? current
  const image = useSkinImage(preview?.id)
  const model = preview?.height !== 64 ? 'classic' : modelOverride ?? (preview?.id === current?.id ? library?.model : 'classic') ?? 'classic'
  const visible = filter === 'recent'
    ? (library?.recent ?? []).flatMap((id) => library?.items.find((item) => item.id === id) ?? [])
    : (library?.items ?? []).filter((item) => filter !== 'favorite' || item.favorite)

  const run = async (operation: () => Promise<unknown>) => {
    setBusy(true)
    setError('')
    try {
      await operation()
      setLibrary(await skinApi.library(guestId))
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setBusy(false)
    }
  }

  return <section className="skin-manager" aria-label="Библиотека скинов">
    {account.kind === 'microsoft'
      ? <div className="settings-device"><AccountSkin account={account} />
        <div><strong>Скин Microsoft · {account.name}</strong><small>Аватар берётся из профиля Java Edition. Загрузка скина в Microsoft из лаунчера недоступна.</small></div></div>
      : <p className="settings-copy">Текущий скин {current ? '· ' + current.name : '· стандартный'}. Этот выбор используется для локального аватара в eekrCraft.</p>}
    {image && preview && <>
      <SkinPreview texture={image} textureHeight={preview.height} model={model} />
      {preview.height === 64 && <Choice label="Модель персонажа" value={model}
        options={[{ value: 'classic', label: 'Классическая' }, { value: 'slim', label: 'Тонкая' }]}
        onChange={(value) => setModelOverride(value as SkinModel)} />}
    </>}
    <div className="settings-row">
      <Action icon={<FilePlus size={16} aria-hidden="true" />} disabled={busy || !desktop.available} onClick={() => void run(async () => {
        const id = await skinApi.import()
        if (id) { setPreviewId(id); setModelOverride(null); setFilter('all') }
      })}>Импортировать PNG</Action>
      {guestId && preview && <Action tone="primary" disabled={busy || (preview.id === current?.id && model === library?.model)}
        onClick={() => void run(() => skinApi.select(guestId, preview.id, model))}>Назначить гостевому аккаунту</Action>}
      {guestId && current && <Action tone="quiet" disabled={busy}
        onClick={() => void run(() => skinApi.select(guestId, null, 'classic'))}>Вернуть стандартный</Action>}
    </div>
    {!desktop.available && <p className="settings-copy">Локальная библиотека доступна в десктопном eekrCraft.</p>}
    {error && <p className="settings-copy" role="alert">{error}</p>}
    {library && <Choice label="Библиотека" value={filter}
      options={[{ value: 'all', label: 'Все скины' }, { value: 'favorite', label: 'Избранное' },
        { value: 'recent', label: 'Недавно использованные' }]} onChange={setFilter} />}
    {library && visible.length === 0 && <p className="settings-copy">{filter === 'all' ? 'Добавьте файл PNG 64×64 или 64×32.' : 'Список пока пуст.'}</p>}
    {visible.length > 0 && <ul className="skin-manager__library">
      {visible.map((item) => <li key={item.id}>
        <Action aria-pressed={item.id === preview?.id} onClick={() => { setPreviewId(item.id); setModelOverride(null) }}>
          {item.name || 'Скин'}<small>64×{item.height}</small>
        </Action>
        <button type="button" className="shell-icon-button" aria-label={(item.favorite ? 'Убрать из избранного: ' : 'В избранное: ') + item.name}
          aria-pressed={item.favorite} disabled={busy} onClick={() => void run(() => skinApi.favorite(item.id, !item.favorite))}>
          <Star size={16} fill={item.favorite ? 'currentColor' : 'none'} aria-hidden="true" />
        </button>
        {removing === item.id ? <>
          <Action disabled={busy} onClick={() => void run(async () => {
            await skinApi.remove(item.id)
            setRemoving(null)
            if (previewId === item.id) setPreviewId(null)
          })}>Удалить из библиотеки</Action>
          <Action tone="quiet" onClick={() => setRemoving(null)}>Отмена</Action>
        </> : <button type="button" className="shell-icon-button" aria-label={'Удалить скин: ' + item.name}
          disabled={busy} onClick={() => setRemoving(item.id)}><Trash2 size={16} aria-hidden="true" /></button>}
      </li>)}
    </ul>}
  </section>
}
