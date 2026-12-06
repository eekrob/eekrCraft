import { Channel } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { Activity, Download, FolderOpen, Play, Square, Terminal } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { command, desktop } from './desktop'
import type { JavaInstallation, LocalProfile } from './desktop'
import { errorMessage } from './useWorkspace'
import type { Account } from './onboarding'

type Stage = 'checkingAccount' | 'checkingProfile' | 'checkingJava' | 'checkingFiles' | 'downloadingLibraries' |
  'downloadingAssets' | 'installingLoader' | 'preparing' | 'starting' | 'running' | 'ready' | 'exited' | 'canceled' | 'failed'
type LaunchProgress = { profileId: string; stage: Stage; completed: number; total: number; message: string }
type Exit = { profileId: string; code: number | null; seconds: number; stopped: boolean; logPath: string }
type Backup = { fileName: string; bytes: number; world: string | null }
type DoctorReport = { gameDirectory: string; java: JavaInstallation | null; javaError: string | null;
  crashReports: string[]; worlds: string[]; freeBytes: number | null; findings: string[] }

export const gameApi = {
  quickProfile: () => command<string | null>('take_quick_launch'),
  forwardQuick: (callback: (id: string) => void) => listen<string>('launcher-quick-launch', ({ payload }) => callback(payload)),
  openLauncher: () => command<void>('open_launcher'),
  shortcut: (id: string) => command<string>('create_profile_shortcut', { id }),
  doctor: (id: string) => command<DoctorReport>('doctor_report', { id }),
  backups: (id: string) => command<Backup[]>('list_world_backups', { id }),
  backup: (id: string, world: string) => command<Backup>('create_world_backup', { id, world }),
  restore: (id: string, fileName: string) => command<string>('restore_world_backup', { id, fileName }),
}

export function useGameLauncher() {
  const [progress, setProgress] = useState<LaunchProgress | null>(null)
  const [active, setActive] = useState(false)
  const [error, setError] = useState('')
  const [exit, setExit] = useState<Exit | null>(null)
  const [installed, setInstalled] = useState<string | null>(null)
  const [logs, setLogs] = useState<string[]>([])
  const pending = useRef(false)
  const operation = useCallback(async (profile: LocalProfile, play: boolean) => {
    if (pending.current) return
    pending.current = true
    setActive(true)
    setError('')
    setExit(null)
    setInstalled(null)
    setLogs([])
    setProgress({ profileId: profile.id, stage: play ? 'checkingAccount' : 'checkingProfile',
      completed: 0, total: 0, message: play ? 'Проверяем право на запуск…' : 'Проверяем профиль…' })
    const channel = new Channel<LaunchProgress>(setProgress)
    try {
      if (play) {
        const log = new Channel<string>((line) => setLogs((lines) => [...lines.slice(-249), line]))
        setExit(await command<Exit>('play_minecraft', { id: profile.id, progress: channel, log }))
      } else {
        await command<void>('install_minecraft', { id: profile.id, progress: channel })
        setInstalled(profile.id)
      }
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      pending.current = false
      setActive(false)
    }
  }, [])
  const interrupt = async (stop: boolean) => {
    if (!active || !progress) return
    try {
      await command<void>(stop ? 'stop_minecraft' : 'cancel_minecraft', { id: progress.profileId })
    } catch (failure) {
      setError(errorMessage(failure))
    }
  }
  return { progress, active, error, exit, installed, logs, operation, interrupt }
}

type Game = ReturnType<typeof useGameLauncher>

export function GamePanel({ profile, account, game, compact, open }: {
  profile?: LocalProfile
  account?: Account
  game: Game
  compact?: boolean
  open?: () => void
}) {
  const [confirmStop, setConfirmStop] = useState(false)
  const running = game.active && game.progress?.stage === 'running'
  const percent = game.progress?.total
    ? Math.min(game.progress.completed / game.progress.total, 1)
    : undefined
  return <section className={compact ? 'compact-launch' : 'game-panel'}>
    <h1 className="shell-greeting">{compact ? 'eekrCraft' : 'Запуск Minecraft'}</h1>
    <p>{profile ? `${profile.name} · Minecraft ${profile.minecraft} · ${profile.loader}` : 'Игровой профиль не выбран.'}</p>
    {!compact && profile && <div className="shell-inline">
      <button className="shell-button shell-button--primary" type="button" disabled={!desktop.available || game.active || account?.kind !== 'microsoft'}
        onClick={() => void game.operation(profile, true)}><Play size={16} /> Играть</button>
      <button className="shell-button" type="button" disabled={!desktop.available || game.active}
        onClick={() => void game.operation(profile, false)}><Download size={16} /> Установить или проверить файлы</button>
      {account?.kind !== 'microsoft' && <p className="shell-note">Для игры войдите в Microsoft-аккаунт с доступом к Java Edition.</p>}
    </div>}
    {game.progress && <div className="game-progress" role="status">
      <strong>{game.progress.message}</strong>
      {game.active && !running && <progress max={1} value={percent} aria-label="Ход подготовки Minecraft" />}
      {game.progress.total > 0 && <span>{game.progress.completed} / {game.progress.total}</span>}
    </div>}
    {game.error && <p className="shell-note" role="alert">{game.error}</p>}
    {game.installed && <p role="status">Установка профиля проверена.</p>}
    {game.exit && <p role="status">Minecraft завершил работу. Код {game.exit.code ?? '—'}. Сессия {Math.round(game.exit.seconds / 60)} мин.</p>}
    <div className="shell-inline">
      {game.active && !running && <button className="shell-button" type="button"
        disabled={game.progress?.stage === 'checkingAccount'} onClick={() => void game.interrupt(false)}>Отменить подготовку</button>}
      {running && (confirmStop
        ? <><button className="shell-button" type="button" onClick={() => { setConfirmStop(false); void game.interrupt(true) }}>Остановить Minecraft</button>
          <button className="shell-button" type="button" onClick={() => setConfirmStop(false)}>Продолжить игру</button></>
        : <button className="shell-button" type="button" onClick={() => setConfirmStop(true)}><Square size={15} /> Остановить…</button>)}
      {open && <button className="shell-button" type="button" onClick={open}>Открыть лаунчер</button>}
    </div>
    {game.logs.length > 0 && <details className="game-console" open={compact ? undefined : true}>
      <summary><Terminal size={16} /> Консоль Minecraft</summary>
      <pre>{game.logs.join('\n')}</pre>
    </details>}
  </section>
}

function bytes(value: number) {
  return new Intl.NumberFormat('ru', { maximumFractionDigits: 1 }).format(value / 1024 ** 2) + ' МБ'
}

export function DoctorPanel({ profile, openFolder, repair, javaSettings, busy }: {
  profile?: LocalProfile; openFolder: () => void; repair: () => void; javaSettings: () => void; busy: boolean
}) {
  const [report, setReport] = useState<DoctorReport | null>(null)
  const [failure, setFailure] = useState('')
  const [pending, setPending] = useState(false)
  const diagnose = () => {
    if (!profile) return
    setPending(true)
    setFailure('')
    void gameApi.doctor(profile.id).then(setReport, (error: unknown) => setFailure(errorMessage(error)))
      .finally(() => setPending(false))
  }
  return <section className="game-panel">
    <h1 className="shell-greeting">Диагностика профиля</h1>
    <div className="shell-inline">
      <button className="shell-button shell-button--primary" type="button" disabled={!profile || pending || !desktop.available} onClick={diagnose}>
        <Activity size={16} /> {pending ? 'Проверяем…' : 'Проверить профиль'}
      </button>
      <button className="shell-button" type="button" disabled={!desktop.available} onClick={openFolder}><FolderOpen size={16} /> Открыть папку</button>
      <button className="shell-button" type="button" disabled={!profile || !desktop.available || busy}
        onClick={repair}>Проверить игровые файлы</button>
      <button className="shell-button" type="button" onClick={javaSettings}>Настроить Java</button>
    </div>
    {failure && <p role="alert">{failure}</p>}
    {report && <dl className="game-details">
      <dt>Папка</dt><dd>{report.gameDirectory}</dd>
      <dt>Java</dt><dd>{report.java?.version ?? report.javaError ?? 'Управляемая Java пока не установлена'}</dd>
      <dt>Свободное место</dt><dd>{report.freeBytes === null ? 'Не определено' : bytes(report.freeBytes)}</dd>
      <dt>Миры</dt><dd>{report.worlds.length}</dd>
      <dt>Отчёты об ошибках</dt><dd>{report.crashReports.join(', ') || 'Нет отчётов'}</dd>
    </dl>}
    {report && (report.findings.length > 0
      ? <ul>{report.findings.map((item) => <li key={item}>{item}</li>)}</ul>
      : <p>В последнем журнале известных ошибок не найдено.</p>)}
  </section>
}

export function VaultPanel({ profile, worlds, refresh }: { profile?: LocalProfile; worlds: string[]; refresh: () => void }) {
  const [backups, setBackups] = useState<Backup[]>([])
  const [selection, setSelection] = useState('')
  const [message, setMessage] = useState('')
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)
  const id = profile?.id
  useEffect(() => {
    if (!id || !desktop.available) return
    let active = true
    void gameApi.backups(id).then((entries) => { if (active) setBackups(entries) },
      (failure: unknown) => { if (active) setError(errorMessage(failure)) })
    return () => { active = false }
  }, [id])
  const run = async (operation: (profileId: string) => Promise<string>) => {
    if (!id || pending) return
    setPending(true)
    setError('')
    setMessage('')
    try {
      setMessage(await operation(id))
      setBackups(await gameApi.backups(id))
      refresh()
    } catch (failure) {
      setError(errorMessage(failure))
    } finally {
      setPending(false)
    }
  }
  const world = worlds.includes(selection) ? selection : worlds[0]
  return <section className="game-panel">
    <h1 className="shell-greeting">Резервные копии миров</h1>
    {!id ? <p>Выберите игровой профиль.</p> : <>
      {world && <div className="shell-inline">
        <label className="control-field"><span>Мир</span><select value={world} onChange={(event) => setSelection(event.target.value)}>
          {worlds.map((name) => <option key={name}>{name}</option>)}</select></label>
        <button className="shell-button shell-button--primary" type="button" disabled={pending}
          onClick={() => void run(async (profileId) => { await gameApi.backup(profileId, world); return `Создана копия мира «${world}».` })}>
          Создать копию
        </button>
      </div>}
      {!backups.length && <p>Для этого профиля пока нет копий.</p>}
      {backups.length > 0 && <div className="shell-list">{backups.map((entry) => <div key={entry.fileName}>
        <Download size={16} /><span><strong>{entry.world ?? 'Копия мира'}</strong>
          <small>{new Intl.DateTimeFormat('ru', { dateStyle: 'medium', timeStyle: 'short' })
            .format(Number(entry.fileName.split('-')[0]) * 1000)} · {bytes(entry.bytes)}</small></span>
        <button className="shell-button" type="button" disabled={pending} onClick={() => void run(async (profileId) =>
          `Мир восстановлен отдельно как «${await gameApi.restore(profileId, entry.fileName)}».`)}>Восстановить копию</button>
      </div>)}</div>}
    </>}
    {pending && <p role="status">Работаем с резервной копией…</p>}
    {message && <p role="status">{message}</p>}
    {error && <p role="alert">{error}</p>}
  </section>
}
