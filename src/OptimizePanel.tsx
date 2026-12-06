import { Activity, Cpu, RotateCcw, Save, Search } from 'lucide-react'
import { useEffect, useState } from 'react'
import { desktop } from './desktop'
import type { HardwareInfo, LocalProfile } from './desktop'
import { Action, Choice } from './JourneyControls'
import type { Profile } from './onboarding'
import { errorMessage } from './useWorkspace'

const modes = {
  eco: { label: 'Экономичный', render: '6–8', simulation: '4–5', graphics: 'Быстрая графика, облака выключены' },
  balanced: { label: 'Сбалансированный', render: '10–12', simulation: '6–8', graphics: 'Плавное освещение, умеренные эффекты' },
  fps: { label: 'Максимальный FPS', render: '8–10', simulation: '5–6', graphics: 'Быстрая графика, шейдеры выключены' },
  quality: { label: 'Высокое качество', render: '14–18', simulation: '8–10', graphics: 'Детальная графика, регулируйте эффекты по нагрузке' },
  custom: { label: 'Пользовательский', render: '', simulation: '', graphics: 'Сравнивайте настройки в одном и том же мире' },
}
type Mode = keyof typeof modes
type Saved = Pick<Profile, 'memory' | 'jvm'>

const gib = 1024 ** 3
const format = new Intl.NumberFormat('ru', { maximumFractionDigits: 1 })

export function OptimizePanel({ profile, save, openMods }: {
  profile?: LocalProfile
  save: (profile: Profile) => Promise<void>
  openMods: () => void
}) {
  const [hardware, setHardware] = useState<HardwareInfo | null>(null)
  const [mode, setMode] = useState<Mode>('balanced')
  const [customMemory, setCustomMemory] = useState<number | null>(null)
  const [jvm, setJvm] = useState<string | null>(null)
  const [previous, setPrevious] = useState<(Saved & { profileId: string }) | null>(null)
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState('')
  const [status, setStatus] = useState('')

  useEffect(() => {
    let active = true
    void desktop.hardware().then((result) => {
      if (active) setHardware(result)
    }).catch((error: unknown) => {
      if (active) setFailure(errorMessage(error))
    })
    return () => { active = false }
  }, [])

  const max = hardware ? Math.max(1, Math.min(128, Math.floor(hardware.maximumMemoryGiB))) : 1
  const baseline = Math.max(1, Math.min(max, hardware?.recommendedMemoryGiB ?? max))
  const preset = {
    eco: Math.min(2, baseline), balanced: baseline, fps: Math.min(6, max, baseline + 1),
    quality: Math.min(8, max, baseline + 2), custom: customMemory ?? Math.min(max, profile?.memory ?? baseline),
  }[mode]
  const recommendation = modes[mode]
  const currentJvm = jvm ?? profile?.jvm ?? ''

  const update = async (values: Saved, restore: boolean) => {
    if (!profile) return
    setBusy(true)
    setFailure('')
    setStatus('')
    try {
      await save({ ...profile, ...values })
      if (restore) {
        setPrevious(null)
        setJvm(null)
        setStatus('Прежние параметры профиля восстановлены.')
      } else {
        setPrevious({ profileId: profile.id, memory: profile.memory ?? null, jvm: profile.jvm ?? null })
        setStatus('Параметры профиля сохранены.')
      }
    } catch (error) {
      setFailure(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return <section className="settings-row" aria-label="Оптимизация профиля">
    <div><h2>Оптимизация профиля</h2>{profile && <p className="settings-copy">{profile.name} · Minecraft {profile.minecraft}</p>}</div>
    {!profile && <p className="settings-copy">Выберите игровой профиль.</p>}
    {hardware ? <div className="settings-device">
      <span className="detail-icon"><Cpu size={20} /></span>
      <div>
        <strong>{hardware.cpu ?? 'Модель процессора недоступна'}</strong>
        <small>{hardware.logicalCores} логических ядер · {format.format(hardware.memoryBytes / gib)} ГиБ ОЗУ</small>
        {!!hardware.gpus.length && <small>{hardware.gpus.map((device) => device.name).join(' · ')}</small>}
        {!!hardware.disks.length && <small>Свободное место · {hardware.disks.map((disk) =>
          disk.mountPoint + ' ' + format.format(disk.availableBytes / gib) + ' ГиБ').join(' · ')}</small>}
      </div>
    </div> : !failure && <p className="settings-copy" role="status">Определяем характеристики…</p>}
    {profile && hardware && <>
      <div className="settings-form-grid">
        <Choice label="Режим" value={mode} options={Object.entries(modes).map(([value, item]) => ({ value, label: item.label }))}
          onChange={(value) => setMode(value as Mode)} />
        {mode === 'custom' && <label className="control-field"><span>Память для Minecraft, ГиБ</span>
          <input type="number" min={1} max={max} step={1} value={customMemory ?? ''} placeholder={String(preset)}
            onChange={(event) => setCustomMemory(event.target.value ? event.target.valueAsNumber : null)} />
        </label>}
        <label className="control-field"><span>Дополнительные аргументы JVM</span>
          <input value={currentJvm} maxLength={8192} placeholder="Используются настройки лаунчера"
            onChange={(event) => setJvm(event.target.value)} />
        </label>
      </div>
      <div className="settings-device">
        <span className="detail-icon"><Activity size={20} /></span>
        <div><strong>Рекомендуемая память · {preset} ГиБ</strong>
          <small>Точная версия Java определяется по метаданным Minecraft.</small>
          {mode !== 'custom' && <small>Дальность прорисовки · {recommendation.render} чанков. Дальность симуляции · {recommendation.simulation} чанков.</small>}
          <small>{recommendation.graphics}.</small>
        </div>
      </div>
      <div className="journey-actions">
        <Action tone="primary" icon={<Save size={16} />} disabled={busy || !Number.isInteger(preset) || preset < 1 || preset > max}
          onClick={() => void update({ memory: preset, jvm: jvm === null ? profile.jvm : jvm.trim() || null }, false)}>Применить к профилю</Action>
        {previous?.profileId === profile.id && <Action icon={<RotateCcw size={16} />} disabled={busy}
          onClick={() => void update({ memory: previous.memory, jvm: previous.jvm }, true)}>Вернуть прежние</Action>}
        <Action icon={<Search size={16} />} disabled={busy} onClick={openMods}>Открыть каталог модов</Action>
      </div>
    </>}
    {status && <p className="settings-copy" role="status">{status}</p>}
    {failure && <p className="settings-copy" role="alert">{failure}</p>}
  </section>
}
