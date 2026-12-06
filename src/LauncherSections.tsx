import { FolderOpen, Map, Puzzle, Radio, RefreshCw, Trash2 } from 'lucide-react'
import { useState } from 'react'
import type { Route } from './NavigationController'
import type { Settings } from './onboarding'
import type { GameInventoryStatus } from './useGameInventory'

function RefreshInventory({ inventory }: { inventory: GameInventoryStatus }) {
  return <button type="button" className="shell-button" aria-busy={inventory.loading} disabled={inventory.loading}
    onClick={inventory.refresh}><RefreshCw size={16} aria-hidden="true" /> Обновить список</button>
}

export function InstalledMods({ inventory }: { inventory: GameInventoryStatus }) {
  const files = inventory.data?.modFiles ?? []
  return <section className="game-panel">
    <div className="shell-inline"><h2>Файлы в папке mods</h2><RefreshInventory inventory={inventory} /></div>
    {inventory.error && <p role="alert">{inventory.error}</p>}
    {files.length ? <div className="shell-list">{files.map((file) => <div key={file}><Puzzle size={17} /><span>{file}</span></div>)}</div>
      : !inventory.loading && <p>Файлов .jar пока нет.</p>}
  </section>
}

export function WorldManager({ action, openFolder, inventory }: {
  action: string; openFolder: () => void; inventory: GameInventoryStatus
}) {
  const recent = action === 'recent'
  const worlds = (inventory.data?.worlds ?? []).slice(0, recent ? 1 : undefined)
  return <section className="game-panel">
    <h1 className="shell-greeting">{recent ? 'Последний мир' : 'Мои миры'}</h1>
    <div className="shell-inline">
      <button type="button" className="shell-button" disabled={!inventory.available} onClick={openFolder}><FolderOpen size={16} /> Открыть папку профиля</button>
      {inventory.available && <RefreshInventory inventory={inventory} />}
    </div>
    {inventory.error && <p role="alert">{inventory.error}</p>}
    {worlds.length ? <div className="shell-list">{worlds.map((world) => <div key={world}><Map size={17} /><span>{world}</span></div>)}</div>
      : !inventory.loading && <p>Миров в выбранном профиле пока нет.</p>}
  </section>
}

export function ServerManager({ action, navigate, servers, save }: {
  action: string
  navigate: (route: Route) => void
  servers: Settings['servers']
  save: (servers: Settings['servers']) => void
}) {
  const [name, setName] = useState('')
  const [address, setAddress] = useState('')
  const [error, setError] = useState('')
  const list = () => navigate({ section: 'servers', action: 'favorites' })
  if (action === 'create') return <form className="game-panel" onSubmit={(event) => {
    event.preventDefault()
    const host = address.trim()
    const title = name.trim()
    if (!title || !/^[a-z0-9.:[\]-]{1,253}$/i.test(host)) {
      setError('Введите название и адрес игрового сервера.')
      return
    }
    if (servers.some((server) => server.address.toLowerCase() === host.toLowerCase())) {
      setError('Этот адрес уже добавлен.')
      return
    }
    save([...servers, { name: title, address: host }])
    list()
  }}>
    <h1 className="shell-greeting">Добавить сервер</h1>
    <div className="shell-inline">
      <label className="control-field"><span>Название</span><input value={name} maxLength={72} onChange={(event) => setName(event.target.value)} /></label>
      <label className="control-field"><span>Адрес</span><input value={address} maxLength={253} placeholder="host:25565" onChange={(event) => setAddress(event.target.value)} /></label>
    </div>
    {error && <p role="alert">{error}</p>}
    <div className="shell-inline"><button type="submit" className="shell-button shell-button--primary">Сохранить сервер</button>
      <button type="button" className="shell-button" onClick={list}>Отмена</button></div>
  </form>
  return <section className="game-panel">
    <h1 className="shell-greeting">Серверы</h1>
    <div className="shell-inline"><button type="button" className="shell-button" onClick={() => navigate({ section: 'servers', action: 'create' })}>Добавить сервер</button></div>
    {servers.length ? <div className="shell-list">{servers.map((server) => <div key={server.address}>
      <Radio size={17} /><span><strong>{server.name}</strong><small>{server.address}</small></span>
      <button type="button" className="shell-icon-button" aria-label={`Убрать ${server.name}`}
        onClick={() => save(servers.filter((entry) => entry.address !== server.address))}><Trash2 size={16} /></button>
    </div>)}</div> : <p>Добавленных серверов пока нет.</p>}
  </section>
}
