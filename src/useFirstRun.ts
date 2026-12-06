import { useMotionValue } from 'motion/react'
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createStarfield } from './starfield'
import { getJourneyWave, getWave } from './wave'
import type { WaveScene } from './wave'

const SWEEP_DURATION = 2_300
const REPLAY_DELAY = 1_090

type Phase = 'intro' | 'sweep' | WaveScene
type Pose = { from: 'intro' | WaveScene; to: WaveScene; amount: number; strength?: number }
type Job = Omit<Pose, 'amount'> & { duration: number; dust: boolean }
type AnimationSettings = { reduced: boolean; particles: boolean; amount: number; accent: string }

export function useFirstRun(completed: boolean, settings: AnimationSettings) {
  const latestSettings = useRef(settings)
  useLayoutEffect(() => { latestSettings.current = settings }, [settings])
  const stage = useRef<HTMLElement>(null)
  const outline = useRef<SVGPathElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const viewport = useRef({ width: 0, height: 0 })
  const replayTimer = useRef<number | undefined>(undefined)
  const initialScene = useRef<Phase>(completed ? 'done' : 'intro').current
  const [phase, setPhase] = useState<Phase>(initialScene)
  const [revision, setRevision] = useState(0)
  const [job, setJob] = useState<Job | null>(null)
  const [busy, setBusy] = useState(false)
  const active = phase !== 'done'
  const progress = useMotionValue(completed ? 1 : 0)
  const phaseProgress = useMotionValue(1)
  const pose = useRef<Pose>(completed
    ? { from: 'done', to: 'done', amount: 1 } : { from: 'intro', to: 'auth', amount: 0 })

  const draw = useCallback((next: Pose) => {
    pose.current = next
    const wave = next.from === 'intro' ? getWave(viewport.current, next.amount)
      : getJourneyWave(viewport.current, next.from, next.to, next.amount, next.strength)
    outline.current?.setAttribute('d', wave.path)
    if (next.from === 'intro') progress.set(next.amount)
    else phaseProgress.set(next.amount)
    return wave
  }, [phaseProgress, progress])

  useLayoutEffect(() => {
    const element = stage.current
    if (!element || !active) return
    const resize = () => {
      viewport.current = { width: element.clientWidth, height: element.clientHeight }
      draw(pose.current)
    }
    const observer = new ResizeObserver(resize)
    resize()
    observer.observe(element)
    return () => observer.disconnect()
  }, [active, draw])

  useLayoutEffect(() => {
    if (!job) return
    const { from, to, duration, strength } = job
    const initial = from === 'intro'
    if (settings.reduced) {
      draw({ from, to, amount: 1 })
      setPhase(to)
      setBusy(false)
      setJob(null)
      return
    }
    const dust = job.dust && canvas.current ? createStarfield(canvas.current, latestSettings.current.accent) : null
    let size = viewport.current
    dust?.resize(size)
    const startTime = performance.now()
    let lastTime = startTime
    let lastAmount = 0
    let frameId = 0
    let wave = draw({ from, to, amount: 0, strength })
    const ambientDuration = 5_300

    const advance = (time: number) => {
      const amount = Math.min(1, Math.max(0, (time - startTime) / duration))
      const elapsed = Math.max(0, (time - lastTime) / 1_000)
      const resized = size !== viewport.current
      if (resized) {
        size = viewport.current
        dust?.resize(size)
      }
      if (resized || amount !== lastAmount) wave = draw({ from, to, amount, strength })
      const ambient = Boolean(dust && to === 'final' && amount === 1 && time - startTime < duration + ambientDuration)
      const hasDust = dust?.frame(wave, ambient ? .44 : amount, elapsed, amount < 1 || ambient,
        initial ? undefined : { ambient, burst: to === 'final', horizontal: true, density: strength })
      if (amount === 1 && lastAmount < 1) {
        if (initial) setPhase(to)
        setBusy(false)
      }
      lastTime = time
      lastAmount = amount
      if (amount < 1 || ambient || hasDust) {
        frameId = requestAnimationFrame(advance)
      } else {
        setJob(null)
      }
    }

    frameId = requestAnimationFrame(advance)
    return () => {
      cancelAnimationFrame(frameId)
      dust?.clear()
    }
  }, [draw, job, settings.reduced])

  const start = useCallback(() => {
    window.clearTimeout(replayTimer.current)
    const options = latestSettings.current
    if (options.reduced) {
      draw({ from: 'intro', to: 'auth', amount: 1 })
      setPhase('auth')
    } else {
      setPhase('sweep')
      setBusy(true)
      setJob({ from: 'intro', to: 'auth', duration: SWEEP_DURATION, dust: options.particles })
    }
  }, [draw])

  const restart = useCallback((replay = false) => {
    window.clearTimeout(replayTimer.current)
    setJob(null)
    setBusy(false)
    draw({ from: 'intro', to: 'auth', amount: 0 })
    phaseProgress.set(1)
    setPhase('intro')
    setRevision((value) => value + 1)
    if (replay) replayTimer.current = window.setTimeout(start, settings.reduced ? 250 : REPLAY_DELAY)
  }, [draw, phaseProgress, settings.reduced, start])

  useEffect(() => {
    if (!active || phase === 'final') return
    const replay = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null
      if (target?.closest('input, textarea, select, [contenteditable="true"]')) return
      const isReplayKey = event.code === 'KeyR' || event.key.toLowerCase() === 'r'
      if (!isReplayKey || event.repeat || event.altKey || event.ctrlKey || event.metaKey) return
      restart(true)
    }
    window.addEventListener('keydown', replay)
    return () => window.removeEventListener('keydown', replay)
  }, [active, phase, restart])

  useEffect(() => () => window.clearTimeout(replayTimer.current), [])

  const navigate = useCallback((to: WaveScene) => {
    if (busy || phase === 'intro' || phase === 'sweep' || phase === to) return
    if (settings.reduced || to === 'done') {
      draw({ from: to, to, amount: 1 })
      setJob(null)
    } else {
      const large = phase === 'auth' || to === 'auth' || to === 'final'
      const duration = (large ? 1_670 : 1_260) * (.8 + settings.amount / 350)
      setJob({ from: phase, to, duration, strength: settings.amount / 70,
        dust: settings.particles && settings.amount > 0 })
      setBusy(true)
    }
    setPhase(to)
  }, [busy, draw, phase, settings.amount, settings.particles, settings.reduced])

  return { busy, canvas, outline, phase, phaseProgress, progress, revision, showDust: Boolean(job?.dust), stage, start, restart, navigate }
}
