import { Film, FolderOpen, Play, RotateCcw, Square } from 'lucide-react'
import { useState } from 'react'
import { Action, Choice, Range, Toggle } from './JourneyControls'
import { LiveWallpaperVideo } from './LiveWallpaper'
import { useMedia } from './onboarding'
import type { Settings } from './onboarding'
import { bundledWallpapers, defaultWallpaper, themeWallpaper, wallpaperFiles } from './wallpaper'
import type { WallpaperPreferences, WallpaperSource } from './wallpaper'

const controls = [
  { key: 'blur', label: 'Размытие', min: 0, max: 40, unit: 'пкс' },
  { key: 'darken', label: 'Затемнение', min: 0, max: 85, unit: '%' },
  { key: 'brightness', label: 'Яркость', min: 0, max: 180, unit: '%' },
  { key: 'saturation', label: 'Насыщенность', min: 0, max: 200, unit: '%' },
  { key: 'opacity', label: 'Непрозрачность', min: 0, max: 100, unit: '%' },
  { key: 'speed', label: 'Скорость', min: 25, max: 200, unit: '%' },
  { key: 'scale', label: 'Масштаб', min: 100, max: 180, unit: '%' },
] as const

export function WallpaperSettings({ settings, update, reduced, launchActive = false }: {
  settings: Settings
  update: (patch: Partial<Settings>) => void
  reduced: boolean
  launchActive?: boolean
}) {
  const wallpaper = settings.wallpaper
  const darkSystem = useMedia('(prefers-color-scheme: dark)')
  const automatic = bundledWallpapers[themeWallpaper(settings.theme === 'system' ? darkSystem ? 'dark' : 'light' : settings.theme)]
  const [preview, setPreview] = useState(false)
  const [importing, setImporting] = useState(false)
  const [error, setError] = useState('')
  const patch = (change: Partial<WallpaperPreferences>) => update({ wallpaper: { ...wallpaper, ...change } })
  const previewAvailability = !wallpaperFiles.supported ? 'Предпросмотр доступен в настольном eekrCraft.'
    : reduced ? 'Включено уменьшение движения. Используется статичный фон.'
      : wallpaper.economy ? 'В экономичном режиме используется статичный фон.'
        : launchActive ? 'Видеофоны приостановлены на время работы Minecraft.' : ''

  const pick = async () => {
    setImporting(true)
    setError('')
    try {
      const custom = await wallpaperFiles.import()
      if (custom) {
        patch({ custom, enabled: true, source: 'custom' })
        setPreview(true)
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setImporting(false)
    }
  }

  return <div className="live-settings">
    <div className="settings-toggle-grid">
      <Toggle label="Живые обои" checked={wallpaper.enabled} onChange={(enabled) => patch({ enabled })} />
      <Toggle label="Экономичный режим" checked={wallpaper.economy}
        description="Показывает статичный фон" onChange={(economy) => patch({ economy })} />
    </div>
    <Choice label="Видео" value={wallpaper.source} onChange={(source) => patch({ source: source as WallpaperSource })}
      options={[
        { value: 'theme', label: 'По теме · ' + automatic.label },
        ...Object.entries(bundledWallpapers).map(([value, { label }]) => ({ value, label })),
        ...(wallpaper.custom ? [{ value: 'custom', label: wallpaper.custom.name }] : []),
      ]} />
    <div className="settings-row">
      <Action icon={<FolderOpen size={16} aria-hidden="true" />} disabled={importing || !wallpaperFiles.canImport}
        onClick={() => void pick()}>{importing ? 'Копируем видео…' : 'Выбрать MP4 или WebM'}</Action>
      <Action icon={preview ? <Square size={14} aria-hidden="true" /> : <Play size={16} aria-hidden="true" />}
        disabled={!!previewAvailability} onClick={() => setPreview(!preview)}>
        {preview ? 'Остановить предпросмотр' : 'Предпросмотр'}
      </Action>
    </div>
    {error && <p className="settings-copy" role="alert">{error}</p>}
    {preview && !previewAvailability ? <LiveWallpaperVideo settings={settings} preview />
      : <p className="settings-hint"><Film size={15} aria-hidden="true" />
        {previewAvailability || 'Видео отображается на главном экране.'}</p>}
    <div className="settings-form-grid">
      {controls.map(({ key, label, min, max, unit }) => <Range key={key} label={label}
        value={wallpaper[key]} min={min} max={max} unit={unit} onChange={(value) => patch({ [key]: value })} />)}
    </div>
    <div className="settings-toggle-grid">
      <Toggle label="Звук видео" checked={wallpaper.sound} onChange={(sound) => patch({ sound })} />
      <Toggle label="Полупрозрачные панели" checked={wallpaper.transparentPanels}
        onChange={(transparentPanels) => patch({ transparentPanels })} />
    </div>
    {wallpaper.transparentPanels && <Range label="Непрозрачность панелей" value={wallpaper.panelOpacity}
      min={75} max={100} unit="%" onChange={(panelOpacity) => patch({ panelOpacity })} />}
    <div className="settings-row">
      <Action icon={<RotateCcw size={16} aria-hidden="true" />} onClick={() => {
        setPreview(false)
        update({ wallpaper: { ...defaultWallpaper, custom: wallpaper.custom, enabled: false } })
      }}>Восстановить стандартный фон</Action>
    </div>
  </div>
}
