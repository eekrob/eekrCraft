import { ArrowDown, ArrowRight, ArrowUp, Film, Map, Palette, RotateCcw } from 'lucide-react'
import type { ReactNode } from 'react'
import { Action, Range, Toggle } from './JourneyControls'
import { defaultHome, homeRegions } from './homeSettings'
import type { HomePreferences, HomeRegion } from './homeSettings'
import type { Settings } from './onboarding'
import './home.css'

const visibility = {
  activity: 'showActivity',
  news: 'showNews',
  worlds: 'showWorlds',
} as const

export function HomeArrangement({ preferences, regions }: {
  preferences: HomePreferences
  regions: Record<HomeRegion, ReactNode>
}) {
  const visible = preferences.order.filter((region) => region in visibility
    ? preferences[visibility[region as keyof typeof visibility]] : true)
  const activity = visible.indexOf('activity')
  const news = visible.indexOf('news')
  const split = activity >= 0 && news >= 0 && Math.abs(activity - news) === 1
  return <div className="home-arrangement">
    {visible.map((region) => <div key={region} data-home-region={region}
      data-split={split && (region === 'activity' || region === 'news') || undefined}>{regions[region]}</div>)}
  </div>
}

export function RecentWorlds({ worlds, open }: { worlds?: string[]; open: () => void }) {
  return <section className="home-worlds">
    <div className="shell-subhead">
      <h2>Недавние миры</h2>
      <button type="button" className="shell-icon-button" aria-label="Открыть список миров" onClick={open}>
        <ArrowRight size={17} aria-hidden="true" />
      </button>
    </div>
    {worlds?.length ? <ul>
      {worlds.slice(0, 3).map((world) => <li key={world}><Map size={16} aria-hidden="true" />{world}</li>)}
    </ul> : <p>{worlds ? 'В папке профиля ещё нет миров.' : 'Список миров пока недоступен.'}</p>}
  </section>
}

const homeSliders = [
  { key: 'sidebar', label: 'Размер бокового меню', min: 85, max: 125 },
  { key: 'wave', label: 'Амплитуда волны', min: 0, max: 140 },
  { key: 'bulge', label: 'Анимация выпуклостей', min: 0, max: 100 },
  { key: 'flyoutSpeed', label: 'Скорость появления кнопок', min: 25, max: 200 },
] as const

export function HomeLayoutSettings({ settings, update, openWallpaper, openDesign }: {
  settings: Settings
  update: (patch: Partial<Settings>) => void
  openWallpaper: () => void
  openDesign: () => void
}) {
  const home = settings.home
  const patch = (change: Partial<HomePreferences>) => update({ home: { ...home, ...change } })
  const move = (index: number, step: 1 | -1) => {
    const order = [...home.order]
    const [region] = order.splice(index, 1)
    order.splice(index + step, 0, region)
    patch({ order })
  }
  return <div className="home-settings">
    <h3>Порядок блоков</h3>
    <ol className="home-settings__order">
      {home.order.map((region, index) => <li key={region}>
        <span>{homeRegions[region]}</span>
        <button type="button" className="shell-icon-button" disabled={index === 0} onClick={() => move(index, -1)}
          aria-label={homeRegions[region] + ' выше'}><ArrowUp size={15} aria-hidden="true" /></button>
        <button type="button" className="shell-icon-button" disabled={index === home.order.length - 1} onClick={() => move(index, 1)}
          aria-label={homeRegions[region] + ' ниже'}><ArrowDown size={15} aria-hidden="true" /></button>
      </li>)}
    </ol>
    <div className="settings-toggle-grid">
      {Object.entries(visibility).map(([region, key]) => <Toggle key={region}
        label={homeRegions[region as keyof typeof visibility]} checked={home[key]} onChange={(checked) => patch({ [key]: checked })} />)}
    </div>
    <div className="settings-form-grid">
      {homeSliders.map(({ key, label, min, max }) => <Range key={key} label={label}
        min={min} max={max} unit="%" value={home[key]} onChange={(value) => patch({ [key]: value })} />)}
    </div>
    <div className="settings-row">
      <Action icon={<Film size={16} aria-hidden="true" />} onClick={openWallpaper}>Живые обои и панели</Action>
      <Action icon={<Palette size={16} aria-hidden="true" />} onClick={openDesign}>Акцентный цвет</Action>
      <Action icon={<RotateCcw size={16} aria-hidden="true" />} onClick={() => update({ home: defaultHome })}>
        Восстановить главную
      </Action>
    </div>
  </div>
}
