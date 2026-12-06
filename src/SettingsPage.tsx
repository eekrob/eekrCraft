import {
  Activity, ArrowLeft, ArrowRight, Check, ChevronRight, CircleHelp, Coffee,
  Cpu, Film, FolderOpen, HardDrive, Info, LayoutGrid, PackageCheck, Palette, Plug, RotateCcw, ScanLine, Server, Settings2, Sparkles, UserRound,
} from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { useEffect, useState } from 'react'
import { desktop } from './desktop'
import { AccountPanel } from './AccountPanel'
import { UpdatePanel } from './UpdatePanel'
import type { UpdateCenter } from './UpdatePanel'
import { HomeLayoutSettings } from './HomePersonalization'
import { SkinSettings } from './SkinSettings'
import { Action, Choice, JourneyActions, Range, Toggle } from './JourneyControls'
import { useSystemPreferences } from './SystemPreferences'
import { errorMessage } from './useWorkspace'
import { WallpaperSettings } from './WallpaperSettings'
import { RuntimeManager } from './RuntimeManager'
import {
  accents, categories, integrations, performanceModes, themes, versionChoices,
} from './onboarding'
import type { Account, Category, JavaVersion, PerformanceMode, RuntimeMode, Settings } from './onboarding'

const details = {
  general: { name: 'eekrSettings', title: 'Общие', description: 'Параметры работы лаунчера', icon: Settings2 },
  runtime: { name: 'eekrRuntime', title: 'Java', description: 'Версии Java и игровое окружение', icon: Coffee },
  design: { name: 'eekrDesign', title: 'Внешний вид', description: 'Темы, акценты и движение', icon: Palette },
  wallpaper: { name: 'eekrDesign · eekrLive', title: 'Живые обои', description: 'Видео и эффекты фона', icon: Film },
  home: { name: 'eekrDesign', title: 'Главный экран', description: 'Блоки, меню и форма волны', icon: LayoutGrid },
  performance: { name: 'eekrPerformance', title: 'Производительность', description: 'Память и режим работы', icon: Activity },
  storage: { name: 'eekrStorage', title: 'Хранилище', description: 'Папки игры и свободное место', icon: HardDrive },
  integrations: { name: 'eekrIntegrations', title: 'Интеграции', description: 'Discord, обновления и уведомления', icon: Plug },
  accounts: { name: 'eekrAccounts', title: 'Аккаунты', description: 'Локальный аккаунт и Microsoft', icon: UserRound },
  skin: { name: 'eekrSkin', title: 'Скины', description: 'Внешний вид персонажа', icon: UserRound },
  updates: { name: 'eekrUpdate', title: 'Обновления', description: 'Параметры обновлений лаунчера', icon: PackageCheck },
  about: { name: 'eekrCore', title: 'О приложении', description: 'Версия и компоненты eekrCraft', icon: Info },
}
export type SettingsCategory = keyof typeof details
const allCategories: SettingsCategory[] = ['general', 'design', 'wallpaper', 'home', 'runtime', 'performance', 'storage', 'integrations', 'accounts', 'skin', 'updates', 'about']

type Preferences = { settings: Settings; update: (patch: Partial<Settings>) => void }
type PageProps = Preferences & { back: () => void; skip: () => void; next: () => void; reduced: boolean }
const toOptions = (values: readonly string[], label = (value: string) => value) => values.map((value) => ({ value, label: label(value) }))

function Hint({ children }: { children: string }) {
  return <p className="settings-hint"><CircleHelp size={15} aria-hidden="true" />{children}</p>
}

function JavaSettings({ settings, update }: Preferences) {
  const { java, javaProgress, readJava } = useSystemPreferences()
  const [verification, setVerification] = useState('')
  const [picking, setPicking] = useState(false)
  const [selected, setSelected] = useState<NonNullable<typeof java.value>[number] | null>(null)
  useEffect(() => readJava(), [readJava])

  const verify = (installations: NonNullable<typeof java.value>) => {
    setVerification(installations.some((installation) => installation.major === Number(settings.javaVersion))
      ? 'Найдена Java ' + settings.javaVersion + '.'
      : 'Java ' + settings.javaVersion + ' среди выбранных установок не найдена.')
  }

  const chooseJava = async () => {
    setPicking(true)
    setVerification('')
    try {
      const installation = await desktop.pickJava()
      if (!installation) return
      setSelected(installation)
      update({ javaPath: installation.path, runtime: 'manual' })
      verify([installation])
    } catch (error) {
      setVerification(errorMessage(error))
    } finally {
      setPicking(false)
    }
  }

  return <>
    <div className="settings-form-grid">
      <Choice label="Источник Java" value={settings.runtime} options={[
        { value: 'managed', label: 'Автоуправляемый Runtime' },
        { value: 'system', label: 'Системная Java' },
        { value: 'manual', label: 'Выбрать установленную Java' },
      ]} onChange={(runtime) => { update({ runtime: runtime as RuntimeMode }); setVerification('') }} />
      <Choice label="Версия Java" value={settings.javaVersion}
        options={toOptions(versionChoices, (version) => version === '21' ? 'Java 21 · Рекомендуется' : 'Java ' + version)}
        onChange={(javaVersion) => { update({ javaVersion: javaVersion as JavaVersion }); setVerification('') }} />
    </div>
    {settings.runtime === 'manual' && <div className="system-path">
      <label className="control-field"><span>Исполняемый файл Java</span>
        <input readOnly value={settings.javaPath} placeholder="Выберите установленную Java" />
      </label>
      <Action icon={<FolderOpen size={16} />} onClick={() => void chooseJava()} disabled={!desktop.available || picking}>
        {picking ? 'Проверяем…' : 'Выбрать и проверить'}</Action>
    </div>}
    <div className="settings-device"><span className="detail-icon"><ScanLine size={20} /></span><div aria-live="polite">
      <strong>{java.loading ? 'Ищем системную Java…' : 'Установленная Java'}</strong>
      {java.loading && javaProgress && javaProgress.total > 0 && <small>Проверено {javaProgress.checked} из {javaProgress.total}</small>}
      {java.error && <small>{java.error}</small>}
      {java.value?.length === 0 && <small>Поддерживаемые установки не найдены.</small>}
    </div><Action icon={<ScanLine size={16} />} onClick={() => readJava(true)} disabled={java.loading || !desktop.available}>Найти снова</Action></div>
    {java.value && java.value.length > 0 && <ul className="system-device-list" aria-label="Установки Java">
      {java.value.map((installation) => <li key={installation.path}>
        <div><strong>Java {installation.version}{installation.architecture ? ' · ' + installation.architecture : ''}</strong><small>{installation.path}</small></div>
        {settings.runtime === 'manual' && <Action tone="quiet" disabled={settings.javaPath === installation.path}
          onClick={() => { setSelected(installation); update({ javaPath: installation.path }); verify([installation]) }}>Выбрать</Action>}
      </li>)}
    </ul>}
    <Action icon={<Server size={16} />} disabled={(!java.value && !selected) || picking || !desktop.available} onClick={() => {
      if (settings.runtime === 'manual') {
        const installation = selected ?? java.value?.find((item) => item.path === settings.javaPath)
        if (installation) verify([installation])
        else setVerification('Выберите установленную Java для проверки.')
      } else verify(java.value ?? [])
    }}>Проверить требуемую версию</Action>
    {verification && <p className="settings-copy" role="status">{verification}</p>}
    <RuntimeManager path={settings.paths.runtime} preferred={settings.javaVersion} onChange={() => readJava(true)} />
  </>
}

function DesignSettings({ settings, update }: Preferences) {
  return <>
    <div className="theme-grid" role="group" aria-label="Тема оформления">
      {(Object.keys(themes) as (keyof typeof themes)[]).map((theme) => {
        const [label, fill, panel, , , text, , , , accent] = themes[theme]
        return <button key={theme} type="button" className="theme-choice" aria-pressed={settings.theme === theme}
          onClick={() => update({ theme })}>
          <span className="theme-preview" style={{ background: fill, color: text, borderColor: panel }}><span style={{ background: panel }} /><i style={{ backgroundColor: accent }} /></span>
          <span>{label}</span>{settings.theme === theme && <Check size={14} />}
        </button>
      })}
      <button type="button" className="theme-choice" aria-pressed={settings.theme === 'system'} onClick={() => update({ theme: 'system' })}>
        <span className="theme-preview theme-preview--system"><span /><i /></span><span>Системная тема</span>{settings.theme === 'system' && <Check size={14} />}
      </button>
    </div>
    <div className="accent-picker">
      <strong>Акцентный цвет</strong>
      <div role="group" aria-label="Акцентный цвет">
        {accents.map(([label, color]) => <button key={color} type="button" className="accent-swatch" title={label} aria-label={label}
          aria-pressed={settings.accent === color} style={{ backgroundColor: color === 'theme' ? 'var(--journey-theme-accent)' : color }}
          onClick={() => update({ accent: color })}>{settings.accent === color ? <Check size={17} /> : color === 'theme' && <Sparkles size={15} />}</button>)}
      </div>
    </div>
    <Range label="Интенсивность анимаций" value={settings.animation} min={0} max={100} unit="%" onChange={(animation) => update({ animation })} />
    <div className="settings-toggle-grid">
      <Toggle label="Звёздные частицы" checked={settings.particles} onChange={(particles) => update({ particles })} />
      <Toggle label="Уменьшение движения" checked={settings.reduced} onChange={(reduced) => update({ reduced })} />
    </div>
  </>
}

const gibibyte = 1024 ** 3
const numberFormat = new Intl.NumberFormat('ru', { maximumFractionDigits: 1 })
const formatSize = (bytes: number) => numberFormat.format(bytes / gibibyte) + ' ГиБ'

function PerformanceSettings({ settings, update }: Preferences) {
  const { hardware, readHardware } = useSystemPreferences()
  useEffect(() => readHardware(), [readHardware])
  const info = hardware.value
  const recommended = info?.recommendedMemoryGiB
  const memoryLimit = Math.max(settings.memory, 2, info?.maximumMemoryGiB ?? 12)
  const gpuNames = info?.gpus.map((gpu) => gpu.name).join(', ')
  return <>
    {hardware.loading && <p className="settings-copy" role="status">Определяем характеристики…</p>}
    {hardware.error && <Hint>{hardware.error}</Hint>}
    <div className="hardware-grid">
      <div><Cpu size={20} /><span>Процессор</span><strong>{info?.cpu || '—'}</strong>
        {info && info.logicalCores > 0 && <span>{info.logicalCores} логических ядер</span>}</div>
      <div><Server size={20} /><span>Видеокарта</span><strong>{gpuNames || '—'}</strong></div>
      <div><Activity size={20} /><span>Память</span><strong>{info ? formatSize(info.memoryBytes) : '—'}</strong>
        {info && <span>Доступно {formatSize(info.availableMemoryBytes)}</span>}</div>
    </div>
    {info?.gpuError && <p className="settings-copy">Видеокарта: {info.gpuError}</p>}
    <Action icon={<RotateCcw size={16} />} disabled={!desktop.available || hardware.loading}
      onClick={() => readHardware(true)}>Обновить данные</Action>
    <div className="settings-row">
      <Choice label="Режим производительности" value={settings.performance} options={[
        ...Object.entries(performanceModes).map(([value, [label]]) => ({ value, label })), { value: 'manual', label: 'Ручной' },
      ]} onChange={(mode) => {
        const performance = mode as PerformanceMode
        const preferred = performance === 'auto' ? recommended ?? performanceModes.auto[1]
          : performance === 'manual' ? settings.memory : performanceModes[performance][1]
        update({ performance, memory: Math.min(preferred, memoryLimit) })
      }} />
      {recommended !== undefined && <p className="settings-copy">Рекомендуемый объём · {recommended} ГиБ</p>}
    </div>
    <Range label="Память для Minecraft" value={settings.memory} min={1} max={memoryLimit} unit="ГиБ"
      onChange={(memory) => update({ memory, performance: 'manual' })} />
    <label className="control-field"><span>Дополнительные аргументы JVM</span>
      <input value={settings.jvm} maxLength={1024} placeholder="-XX:+UseG1GC" onChange={(event) => update({ jvm: event.target.value })} /></label>
  </>
}

const pathTitles = { minecraft: 'Minecraft', profiles: 'Игровые профили', mods: 'Модификации', runtime: 'Runtime' }
function StorageSettings({ settings, update }: Preferences) {
  const { defaultPaths, hardware, readHardware } = useSystemPreferences()
  const [operation, setOperation] = useState('')
  const [message, setMessage] = useState('')
  useEffect(() => readHardware(), [readHardware])

  const run = async (label: string, action: () => Promise<void>) => {
    setOperation(label)
    setMessage('')
    try {
      await action()
    } catch (error) {
      setMessage(errorMessage(error))
    } finally {
      setOperation('')
    }
  }

  return <>
    {hardware.loading && <p className="settings-copy" role="status">Получаем свободное место…</p>}
    {hardware.error && <Hint>{hardware.error}</Hint>}
    {hardware.value?.disks.length === 0 && <Hint>Не удалось определить доступные накопители.</Hint>}
    {hardware.value?.disks.map((disk) => <div className="storage-display" key={disk.mountPoint}>
      <div><span>{disk.name || disk.mountPoint}{disk.name && disk.name !== disk.mountPoint ? ' · ' + disk.mountPoint : ''}</span>
        <strong>{formatSize(disk.availableBytes)} из {formatSize(disk.totalBytes)} свободно</strong></div>
      <div className="meter" aria-hidden="true"><span style={{ width: (disk.totalBytes ? Math.min(100, 100 * disk.availableBytes / disk.totalBytes) : 0) + '%' }} /></div>
    </div>)}
    <div className="settings-form-grid">
      {(Object.keys(pathTitles) as (keyof typeof pathTitles)[]).map((key) => <div className="system-path" key={key}>
        <label className="control-field"><span>{pathTitles[key]}</span>
          <input value={settings.paths[key]} placeholder={defaultPaths[key] || 'Выберите папку'} readOnly />
        </label>
        <Action className="icon-action" icon={<FolderOpen size={17} />} aria-label={'Выбрать папку: ' + pathTitles[key]}
          disabled={!desktop.available || !!operation} onClick={() => void run(key, async () => {
            const path = await desktop.pickDirectory(settings.paths[key] || undefined)
            if (path) update({ paths: { ...settings.paths, [key]: path } })
          })} />
      </div>)}
    </div>
    <div className="settings-row">
      <Action icon={<RotateCcw size={16} />} disabled={!desktop.available || !!operation}
        onClick={() => update({ paths: { ...defaultPaths } })}>Вернуть стандартные пути</Action>
      <Action tone="primary" icon={<FolderOpen size={16} />} disabled={!desktop.available || !!operation}
        onClick={() => void run('prepare', async () => {
          await desktop.prepareDirectories(settings.paths)
          setMessage('Игровые папки готовы.')
          readHardware(true)
        })}>{operation === 'prepare' ? 'Готовим папки…' : 'Создать папки'}</Action>
    </div>
    {message && <p className="settings-copy" role="status">{message}</p>}
  </>
}

const panelFor = { runtime: JavaSettings, design: DesignSettings, performance: PerformanceSettings, storage: StorageSettings }

function IntegrationSettings({ settings, update, section }: Preferences & { section: 'general' | 'integrations' | 'updates' | 'onboarding' }) {
  const keys = {
    general: ['tray'],
    integrations: ['tray', 'updates', 'updateAlerts'],
    updates: ['updates', 'updateAlerts'],
    onboarding: ['tray', 'updates', 'updateAlerts'],
  }[section] as (keyof typeof integrations)[]
  return <>
    <div className="settings-toggle-grid">{keys.map((key) => <Toggle key={key}
      label={integrations[key]} checked={settings.integrations[key]}
      onChange={(checked) => update({ integrations: { ...settings.integrations, [key]: checked } })} />)}</div>
  </>
}

function AboutSettings() {
  const [version, setVersion] = useState('')
  useEffect(() => {
    if (!desktop.available) return
    let current = true
    void desktop.version().then((value) => { if (current) setVersion(value) }, () => undefined)
    return () => { current = false }
  }, [])
  return <>
    <p className="settings-copy">eekrCraft{version && ' · ' + version}</p>
    <p className="settings-copy">Десктопный лаунчер Minecraft. Ядро написано на Rust, интерфейс работает в Tauri 2.</p>
  </>
}

type SettingsManagerProps = Preferences & {
  reduced: boolean
  initialCategory?: SettingsCategory
  account: Account
  accounts: Account[]
  microsoftLoginAvailable: boolean
  updates: UpdateCenter
  resetFirstRun: () => void
  launchActive?: boolean
}

export function SettingsManager({ settings, update, reduced, initialCategory = 'general', account, accounts, microsoftLoginAvailable, updates, resetFirstRun, launchActive }: SettingsManagerProps) {
  const [category, setCategory] = useState(initialCategory)
  const [confirmReset, setConfirmReset] = useState(false)
  const detail = details[category]
  const CurrentPanel = category in panelFor ? panelFor[category as keyof typeof panelFor] : null
  return <section className="settings-manager" aria-label="Настройки eekrCraft" data-reduced={reduced ? '' : undefined}>
    <nav className="settings-directory settings-manager__directory" aria-label="Категории настроек">
      {allCategories.map((id) => {
        const { title, description, icon: Icon } = details[id]
        return <button type="button" className="settings-entry" key={id} aria-current={id === category ? 'page' : undefined}
          onClick={() => { setCategory(id); setConfirmReset(false) }}>
          <Icon className="settings-entry__icon" size={20} strokeWidth={1.6} aria-hidden="true" />
          <span className="settings-entry__copy"><strong>{title}</strong><span>{description}</span></span>
          <ChevronRight className="settings-entry__arrow" size={16} aria-hidden="true" />
        </button>
      })}
    </nav>
    <AnimatePresence mode="wait" initial={false}>
      <motion.section key={category} className="settings-detail" aria-label={detail.title}
        initial={{ opacity: 0, x: reduced ? 0 : 8 }} animate={{ opacity: 1, x: 0 }}
        exit={{ opacity: 0, x: reduced ? 0 : -8 }} transition={{ duration: reduced ? .08 : .16 }}>
        <div className="settings-detail__head"><div><span>{detail.name}</span><h2>{detail.title}</h2></div></div>
        {CurrentPanel && <CurrentPanel settings={settings} update={update} />}
        {category === 'wallpaper' && <WallpaperSettings settings={settings} update={update} reduced={reduced} launchActive={launchActive} />}
        {category === 'home' && <HomeLayoutSettings settings={settings} update={update}
          openWallpaper={() => setCategory('wallpaper')} openDesign={() => setCategory('design')} />}
        {(category === 'general' || category === 'integrations' || category === 'updates') &&
          <IntegrationSettings settings={settings} update={update} section={category} />}
        {category === 'accounts' && <AccountPanel account={account} accounts={accounts} microsoftLoginAvailable={microsoftLoginAvailable} />}
        {category === 'skin' && <SkinSettings key={account.id ?? account.name} account={account} />}
        {category === 'updates' && <UpdatePanel settings={settings} update={update} center={updates} playing={launchActive} />}
        {category === 'general' && <>
          <Choice label="Окно после запуска Minecraft" value={settings.gameBehavior} options={[
            { value: 'keep', label: 'Оставить открытым' }, { value: 'minimize', label: 'Свернуть' },
            { value: 'tray', label: 'Свернуть в трей' }, { value: 'hide', label: 'Скрыть' },
          ]} onChange={(gameBehavior) => update({ gameBehavior: gameBehavior as Settings['gameBehavior'] })} />
          <Toggle label="Восстановить окно после выхода из игры" checked={settings.restoreAfterPlay}
            onChange={(restoreAfterPlay) => update({ restoreAfterPlay })} />
          <div className="settings-row">
          {confirmReset ? <>
            <Action tone="primary" onClick={resetFirstRun}>Повторить First Run</Action>
            <Action tone="quiet" onClick={() => setConfirmReset(false)}>Отмена</Action>
          </> : <Action icon={<RotateCcw size={16} />} onClick={() => setConfirmReset(true)}>Начать первоначальную настройку заново</Action>}
        </div></>}
        {category === 'about' && <AboutSettings />}
      </motion.section>
    </AnimatePresence>
  </section>
}

export function SettingsPage({ settings, update, back, skip, next, reduced }: PageProps) {
  const [category, setCategory] = useState<Category | null>(null)
  const CurrentPanel = category !== null && category !== 'integrations' ? panelFor[category] : null
  return <div className="settings-sheet">
    <div className="settings-heading">
      <h1 tabIndex={-1}>Настройки</h1>
      <p>Настройте ваш клиент</p>
      <div className="settings-progress">
        <div aria-hidden="true" className="settings-progress__ticks">
          {categories.map((id) => <i key={id} data-reviewed={settings.reviewed.includes(id)} />)}
        </div>
        <span><b>{settings.reviewed.length} из {categories.length}</b> проверено</span>
      </div>
    </div>
    <div className="settings-workspace">
      <AnimatePresence mode="wait" initial={false}>
        {category === null ? (
          <motion.div key="categories" className="settings-directory" initial={{ opacity: 0, x: reduced ? 0 : -6 }} animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: reduced ? 0 : -5 }} transition={{ duration: .18 }}>
            {categories.map((id) => {
              const detail = details[id]
              const Icon = detail.icon
              const completed = settings.reviewed.includes(id)
              return <button type="button" className="settings-entry" key={id} onClick={() => setCategory(id)}>
                <Icon className="settings-entry__icon" size={23} strokeWidth={1.55} aria-hidden="true" />
                <span className="settings-entry__copy">
                  <strong>{detail.title}</strong>
                  <span>{detail.description}</span>
                </span>
                <span className="settings-entry__module">{detail.name}</span>
                {completed ? <Check className="settings-entry__check" size={17} role="img" aria-label="Настроено" />
                  : <ChevronRight className="settings-entry__arrow" size={17} aria-hidden="true" />}
              </button>
            })}
          </motion.div>
        ) : (
          <motion.section key={category} className="settings-detail" aria-label={details[category].title}
            initial={{ opacity: 0, x: reduced ? 0 : 9 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: reduced ? 0 : 8 }} transition={{ duration: .2 }}>
            <div className="settings-detail__head">
              <div><span>{details[category].name}</span><h2>{details[category].title}</h2></div>
              <Action tone="quiet" icon={<ArrowLeft size={16} />} onClick={() => setCategory(null)}>К категориям</Action>
            </div>
            {CurrentPanel && <CurrentPanel settings={settings} update={update} />}
            {category === 'integrations' && <IntegrationSettings settings={settings} update={update} section="onboarding" />}
            <div className="detail-footer">
              <Action tone="primary" icon={<Check size={16} />} onClick={() => {
                if (!settings.reviewed.includes(category)) update({ reviewed: [...settings.reviewed, category] })
                setCategory(null)
              }}>Готово</Action>
            </div>
          </motion.section>
        )}
      </AnimatePresence>
    </div>
    {category === null && <JourneyActions back={back} skip={skip} next={next} />}
    {category !== null && <footer className="journey-actions">
      <Action onClick={() => setCategory(null)} icon={<ArrowLeft size={17} />}>Назад</Action>
      <Action tone="quiet" onClick={next} end={<ArrowRight size={17} />}>Продолжить</Action>
    </footer>}
  </div>
}
