import { ArrowRight, Users } from 'lucide-react'
import { animate, AnimatePresence, cubicBezier, motion, MotionConfig, useMotionValue, useTransform } from 'motion/react'
import type { MotionStyle, MotionValue } from 'motion/react'
import { useCallback, useEffect, useRef, useState } from 'react'
import { desktop } from './desktop'
import startupIcon from '../src-tauri/icons/128x128.png'
import { useMicrosoftLogin } from './AccountPanel'
import { GamePanel, gameApi, useGameLauncher } from './GamePanel'
import { FinishSequence, JourneyHeader, settle } from './JourneyScene'
import { LauncherShell } from './LauncherShell'
import { ProfilePage } from './ProfilePage'
import { SettingsPage } from './SettingsPage'
import { SystemPreferencesProvider } from './SystemPreferences'
import { ThemeProvider } from './ThemeProvider'
import { TourPage } from './TourPage'
import { beforeLauncherClose } from './UpdatePanel'
import { WindowChrome } from './WindowChrome'
import {
  defaultProfile, paletteFor, recommendedSettings, useMedia, validNickname,
} from './onboarding'
import type { Account, Profile } from './onboarding'
import { useFirstRun } from './useFirstRun'
import { errorMessage, useInitialWorkspace, useWorkspace } from './useWorkspace'
import type { Workspace } from './useWorkspace'

const arrive = cubicBezier(0.22, 1, 0.36, 1)
const dock = cubicBezier(0.48, 0, 0.18, 1)
const enter = { opacity: 1, y: 0 }
const buttonFeedback = { scale: 0.98 }

type SceneStyle = MotionStyle & {
  '--logo-travel': MotionValue<number>
  '--heading-travel': MotionValue<number>
}

function MicrosoftMark() {
  return (
    <svg aria-hidden="true" viewBox="0 0 23 23" focusable="false">
      <path fill="#F25022" d="M0 0h11v11H0z" />
      <path fill="#7FBA00" d="M12 0h11v11H12z" />
      <path fill="#00A4EF" d="M0 12h11v11H0z" />
      <path fill="#FFB900" d="M12 12h11v11H12z" />
    </svg>
  )
}

function Wordmark() {
  return <><span className="wordmark__accent">eekr</span>Craft</>
}

const initialQuickProfile = desktop.available ? gameApi.quickProfile().catch(() => null) : Promise.resolve(null)

export function App() {
  const { workspace, error, retry } = useInitialWorkspace()
  const [splashElapsed, setSplashElapsed] = useState(!desktop.available)
  const [quickId, setQuickId] = useState<string | null | undefined>(undefined)
  const game = useGameLauncher()
  const started = useRef<string | null>(null)
  useEffect(() => {
    if (!desktop.available) return
    const timer = window.setTimeout(() => setSplashElapsed(true), 500)
    return () => window.clearTimeout(timer)
  }, [])
  useEffect(() => {
    let active = true
    void initialQuickProfile.then((id) => { if (active) setQuickId(id) })
    return () => { active = false }
  }, [])
  const quickProfile = workspace?.profiles.find((profile) => profile.id === quickId && !profile.archived)
  useEffect(() => {
    if (quickProfile && started.current !== quickProfile.id) {
      started.current = quickProfile.id
      void game.operation(quickProfile, true)
    }
  }, [game.operation, quickProfile])
  if (!workspace || quickId === undefined || !splashElapsed) return <>
    <WindowChrome />
    <main className="launch-splash" aria-busy={!error}>
      <div className="launch-splash__content">
        <img className="launch-splash__icon" src={startupIcon} alt="" />
        <h1><span>eekr</span>Craft</h1>
        {!error && <div className="launch-splash__progress" aria-hidden="true" />}
        <p role={error ? 'alert' : 'status'}>{error || 'Читаем настройки и профили…'}</p>
        {error && <button className="start-button" type="button" onClick={retry}>Повторить</button>}
      </div>
    </main>
  </>
  if (quickId !== null) return <ThemeProvider palette={paletteFor(workspace.settings, false)} reduced={workspace.settings.reduced}>
    <WindowChrome />
    <main className="desktop-startup"><GamePanel compact profile={quickProfile} game={game} open={() => {
      setQuickId(null)
      void gameApi.openLauncher().catch(() => undefined)
    }} /></main>
  </ThemeProvider>
  return <LauncherWorkspace initial={workspace} game={game} />
}

function LauncherWorkspace({ initial, game }: { initial: Workspace; game: ReturnType<typeof useGameLauncher> }) {
  const { workspace, settings, updateSettings, settingsError, flushSettings, complete, reset,
    saveProfile, selectProfile, deleteProfile } = useWorkspace(initial)
  const [profile, setProfile] = useState(defaultProfile)
  const [acceptedProfile, setAcceptedProfile] = useState<Profile | null>(null)
  const [account, setAccount] = useState<Account | null>(initial.completion?.account ?? null)
  const [nicknameDraft, setNicknameDraft] = useState(account?.name ?? '')
  const [nicknameRequested, setNicknameRequested] = useState(false)
  const [finishSaved, setFinishSaved] = useState(false)
  const [finishError, setFinishError] = useState('')
  const [actionError, setActionError] = useState('')
  const [version, setVersion] = useState('')
  const oauth = useMicrosoftLogin()
  const systemReduced = useMedia('(prefers-reduced-motion: reduce)')
  const darkSystem = useMedia('(prefers-color-scheme: dark)')
  const reduced = systemReduced || settings.reduced || settings.animation === 0
  const configuredPalette = paletteFor(settings, darkSystem)
  const { busy, canvas, outline, phase, progress, revision, showDust, stage, start, restart, navigate } = useFirstRun(
    initial.completion !== null, { reduced, particles: settings.particles, amount: settings.animation, accent: configuredPalette.accent },
  )
  const heading = useRef<HTMLHeadingElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  const centerLogo = useMotionValue(0)
  const logoTravel = useTransform(progress, [0.08, 0.84], [0, 1], { ease: dock })
  const headingTravel = useTransform(progress, [0.14, 0.88], [0, 1], { ease: dock })
  const startOpacity = useTransform(progress, [0, 0.19], [1, 0])
  const startExit = useTransform(progress, [0, 0.22], [0, 10])
  const authOpacity = useTransform(progress, [0.65, 0.93], [0, 1], { ease: arrive })
  const authEntrance = useTransform(progress, [0.63, 0.94], [19, 0], { ease: arrive })
  const guestOpacity = useTransform(progress, [0.71, 0.99], [0, 1], { ease: arrive })
  const guestEntrance = useTransform(progress, [0.69, 1], [19, 0], { ease: arrive })
  const logoLayout = useTransform(() => logoTravel.get() * (1 - centerLogo.get()))
  const canStart = phase === 'intro'
  const authReady = phase === 'auth' && !busy
  const showWelcome = canStart || phase === 'sweep' || phase === 'auth'
  const journey = phase === 'settings' || phase === 'profile' || phase === 'tour' ? phase : null
  const headingVisibility = { duration: reduced ? .08 : .29, delay: reduced && showWelcome ? .08 : 0 }
  const showFinal = phase === 'final'
  const showDone = phase === 'done'
  const palette = showWelcome ? paletteFor(recommendedSettings, darkSystem) : configuredPalette
  const sceneOffset = 13 * settings.animation / recommendedSettings.animation
  const sceneStyle: SceneStyle = {
    '--logo-travel': logoLayout, '--heading-travel': headingTravel,
  }

  useEffect(() => {
    if (!desktop.available) return
    let active = true
    void desktop.version().then((next) => {
      if (active) setVersion(next)
    }, () => undefined)
    return () => { active = false }
  }, [])

  useEffect(() => {
    if (reduced) {
      centerLogo.set(showFinal ? 1 : 0)
      return
    }
    const animation = animate(centerLogo, showFinal ? 1 : 0, { duration: .73, delay: showFinal ? .81 : 0, ease: settle })
    return () => animation.stop()
  }, [centerLogo, reduced, showFinal])

  useEffect(() => {
    if (phase === 'auth' && !busy) heading.current?.focus({ preventScroll: true })
    if ((journey || showDone) && !busy) {
      panel.current?.scrollTo(0, 0)
      const focus = window.setTimeout(() => stage.current?.querySelector<HTMLElement>('.journey-body h1, .journey-done h1')?.focus({ preventScroll: true }), 40)
      return () => window.clearTimeout(focus)
    }
  }, [busy, journey, phase, showDone, stage])

  const openGuest = () => {
    setNicknameRequested(false)
    navigate('settings')
  }
  const confirmGuest = () => {
    if (!validNickname(nicknameDraft)) {
      setNicknameRequested(true)
      return
    }
    setAccount({ kind: 'guest', name: nicknameDraft })
    setNicknameRequested(false)
  }
  const goToProfile = (useRecommended: boolean) => {
    if (!account?.name) {
      setNicknameRequested(true)
      return
    }
    if (useRecommended) updateSettings({ ...recommendedSettings, paths: workspace.defaultPaths })
    navigate('profile')
  }
  const goToTour = (create: boolean) => {
    setAcceptedProfile(create ? { ...profile, name: profile.name.trim() } : null)
    navigate('tour')
  }
  const saveFirstRun = useCallback(() => {
    if (!account?.name) return
    setFinishSaved(false)
    setFinishError('')
    void complete(account, acceptedProfile).then(() => setFinishSaved(true), (error: unknown) => setFinishError(errorMessage(error)))
  }, [acceptedProfile, account, complete])
  const completeFinish = useCallback(() => navigate('done'), [navigate])

  const resetFirstRun = () => {
    setActionError('')
    void reset().then(() => {
      setAccount(null)
      setNicknameDraft('')
      setAcceptedProfile(null)
      setProfile(defaultProfile)
      setFinishSaved(false)
      setFinishError('')
      restart()
    }, (error: unknown) => setActionError(errorMessage(error)))
  }

  const introOffset = reduced ? 0 : 13
  const introDuration = reduced ? 0.14 : 0.56
  const logoTransition = { duration: introDuration, delay: reduced ? 0 : 0.12, ease: arrive }
  const headingTransition = { duration: introDuration, delay: reduced ? 0 : 0.29, ease: arrive }

  return <MotionConfig reducedMotion={reduced ? 'always' : 'user'}>
    <ThemeProvider palette={palette} reduced={reduced}>
    <WindowChrome beforeClose={async () => {
      await flushSettings()
      if (desktop.available) await beforeLauncherClose()
    }} />
    <SystemPreferencesProvider defaultPaths={workspace.defaultPaths}>
    {showDone && workspace.completion ? <LauncherShell account={workspace.completion.account} accounts={workspace.accounts}
      microsoftLoginAvailable={workspace.microsoftLoginAvailable} game={game} settings={settings}
      updateSettings={updateSettings} reduced={reduced} resetFirstRun={resetFirstRun} profiles={workspace.profiles}
      savedPaths={workspace.settings.paths}
      selectedProfileId={workspace.activeProfileId} saveProfile={saveProfile} selectProfile={selectProfile}
      deleteProfile={deleteProfile} openGameFolder={async () => { await flushSettings(); await desktop.openGameDirectory() }} version={version} /> :
    <motion.main ref={stage} className="launcher" data-phase={phase}
      data-busy={busy ? '' : undefined} data-reduced={reduced ? '' : undefined} style={sceneStyle}>
      <svg className="backdrop" aria-hidden="true" focusable="false">
        <defs>
          <path id="sweep-outline" ref={outline} />
          <clipPath id="sweep-clip"><use href="#sweep-outline" /></clipPath>
        </defs>
        <use href="#sweep-outline" />
      </svg>

      <AnimatePresence>
        {showFinal && !reduced && <motion.div key="finish-glow" className="finish-glow" aria-hidden="true"
          initial={{ opacity: 0 }} animate={{ opacity: [.12, .48, .16] }} exit={{ opacity: 0, transition: { duration: .48 } }}
          transition={{ duration: 4.1, repeat: 1, ease: 'easeInOut' }} />}
      </AnimatePresence>
      {showDust && <canvas className="stardust" ref={canvas} aria-hidden="true" />}

      <div className="type-layer" key={revision}>
        <div className="wordmark-anchor">
          <motion.div className="wordmark" initial={{ opacity: 0, y: introOffset }} animate={enter} transition={logoTransition}><Wordmark /></motion.div>
        </div>
        <motion.div className="headline-anchor" animate={{ opacity: showWelcome ? 1 : 0 }} transition={headingVisibility}>
          <motion.h1 className="headline" ref={heading} tabIndex={-1} aria-hidden={!showWelcome}
            initial={{ opacity: 0, y: introOffset }} animate={enter} transition={headingTransition}>Начнём?</motion.h1>
        </motion.div>
      </div>

      <div className="type-layer type-layer--on-graphite" aria-hidden="true" key={'light-' + revision}>
        <div className="wordmark-anchor">
          <motion.div className="wordmark" initial={{ opacity: 0, y: introOffset }} animate={enter} transition={logoTransition}><Wordmark /></motion.div>
        </div>
        <motion.div className="headline-anchor" animate={{ opacity: showWelcome ? 1 : 0 }} transition={headingVisibility}>
          <motion.div className="headline" initial={{ opacity: 0, y: introOffset }} animate={enter} transition={headingTransition}>Начнём?</motion.div>
        </motion.div>
      </div>

      {(canStart || phase === 'sweep') && (
        <motion.div className="start-anchor" style={{ opacity: startOpacity, y: startExit }} inert={!canStart}>
          <motion.button className="start-button" key={revision} type="button" onClick={start}
            initial={{ opacity: 0, y: introOffset }} animate={enter} transition={{ duration: introDuration, delay: reduced ? 0 : 0.48, ease: arrive }}
            whileTap={reduced ? undefined : buttonFeedback}>
            <span>Начать</span><ArrowRight aria-hidden="true" size={19} strokeWidth={1.85} />
          </motion.button>
        </motion.div>
      )}

      <AnimatePresence initial={false}>
        {(phase === 'sweep' || phase === 'auth') && (
          <motion.section key="auth" className="auth-actions" aria-label="Способ входа" inert={!authReady}
            initial={reduced ? { opacity: 0 } : false}
            animate={{ opacity: 1, transition: { duration: reduced ? .14 : .27, delay: reduced ? .09 : 0 } }}
            exit={{ opacity: 0, transition: { duration: reduced ? .08 : .27 } }}>
            <motion.div style={{ opacity: authOpacity, y: authEntrance }}>
              <motion.button className="auth-button auth-button--microsoft" type="button" disabled={!desktop.available || oauth.busy}
                aria-describedby="microsoft-status" whileTap={reduced ? undefined : buttonFeedback}
                onClick={() => workspace.microsoftLoginAvailable ? void oauth.login((verified) => {
                  setAccount(verified)
                  setNicknameRequested(false)
                  navigate('settings')
                }) : oauth.openOfficial()}>
                <MicrosoftMark /><span>{oauth.busy ? 'Вход через Microsoft…' : workspace.microsoftLoginAvailable
                  ? 'Войти через Microsoft' : 'Официальный Minecraft Launcher ↗'}</span>
              </motion.button>
            </motion.div>
            <motion.div style={{ opacity: guestOpacity, y: guestEntrance }}>
              <motion.button className="auth-button auth-button--guest" type="button"
                disabled={oauth.busy} onClick={openGuest} whileTap={reduced ? undefined : buttonFeedback}>
                <Users aria-hidden="true" strokeWidth={1.7} /><span>Продолжить как гость</span>
              </motion.button>
            </motion.div>
            <p className="auth-note" id="microsoft-status" role={oauth.error ? 'alert' : 'status'}>
              {oauth.error || oauth.stage || (workspace.microsoftLoginAvailable
                ? 'Вход Microsoft откроется в системном браузере.'
                : 'Скачать Minecraft в eekrCraft можно как гость. Для входа пока используйте официальный лаунчер.')}
            </p>
            {oauth.busy && <button className="shell-button" type="button" onClick={oauth.cancel}>Отменить вход</button>}
          </motion.section>
        )}
      </AnimatePresence>

      <AnimatePresence>
        {journey && <motion.div className="journey-scene" key="journey" initial={{ opacity: 0, y: reduced ? 0 : sceneOffset }}
          animate={{ opacity: 1, y: 0, transition: { duration: reduced ? .14 : .55, delay: reduced ? .10 : .81, ease: settle } }}
          exit={{ opacity: 0, y: reduced ? 0 : -10, transition: { duration: reduced ? .08 : .33 } }} inert={busy}>
          <JourneyHeader phase={journey} account={account} draft={nicknameDraft}
            setDraft={(value) => { setNicknameDraft(value); setNicknameRequested(false) }}
            confirm={confirmGuest} requested={nicknameRequested} reduced={reduced} />
          <div className="journey-body" ref={panel}>
            <AnimatePresence mode="wait" initial={false}>
              <motion.section className="journey-panel" key={journey} initial={{ opacity: 0, y: reduced ? 0 : 11 }}
                animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: reduced ? 0 : -9 }} transition={{ duration: reduced ? .14 : .26, ease: settle }}>
                {journey === 'settings' && <SettingsPage settings={settings} update={updateSettings} reduced={reduced}
                  back={() => navigate('auth')} skip={() => goToProfile(true)} next={() => goToProfile(false)} />}
                {journey === 'profile' && <ProfilePage profile={profile} setProfile={setProfile} reduced={reduced}
                  manualJava={'Java ' + settings.javaVersion} back={() => navigate('settings')}
                  skip={() => goToTour(false)} next={() => goToTour(true)} />}
                {journey === 'tour' && <TourPage reduced={reduced} back={() => navigate('profile')}
                  finish={() => { navigate('final'); saveFirstRun() }} />}
              </motion.section>
            </AnimatePresence>
          </div>
        </motion.div>}
      </AnimatePresence>
      <AnimatePresence>
        {showFinal && <motion.div key="final" className="finish-layer" exit={{ opacity: 0, transition: { duration: .29 } }}>
          <FinishSequence nickname={account?.name ?? ''} active={!busy} reduced={reduced} saved={finishSaved}
            error={finishError} retry={saveFirstRun} back={() => navigate('settings')} complete={completeFinish} />
        </motion.div>}
      </AnimatePresence>
    </motion.main>}
    {(!desktop.available || settingsError || actionError) && <aside className="desktop-status">
      {!desktop.available && <span>Предпросмотр в браузере · настройки действуют до перезагрузки</span>}
      {settingsError && <p role="alert">Настройки не сохранены. {settingsError} <button type="button" onClick={() => void flushSettings()}>Повторить</button></p>}
      {actionError && <p role="alert">{actionError} <button type="button" onClick={() => setActionError('')}>Закрыть</button></p>}
    </aside>}
    </SystemPreferencesProvider>
    </ThemeProvider>
  </MotionConfig>
}
