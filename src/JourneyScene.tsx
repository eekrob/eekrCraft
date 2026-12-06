import { ArrowRight, Check, UserRound } from 'lucide-react'
import { AnimatePresence, motion, useIsPresent } from 'motion/react'
import { useEffect, useRef, useState } from 'react'
import { Action } from './JourneyControls'
import { validNickname } from './onboarding'
import type { Account } from './onboarding'

export type JourneyPhase = 'settings' | 'profile' | 'tour'
const steps = {
  settings: ['01', 'Настройки'],
  profile: ['02', 'Игровой профиль'],
  tour: ['03', 'Знакомство'],
}
export const settle = [0.22, 1, 0.36, 1] as const

export function JourneyHeader({ phase, account, draft, setDraft, confirm, requested, reduced }: {
  phase: JourneyPhase; account: Account | null; draft: string; setDraft: (value: string) => void; confirm: () => void; requested: boolean; reduced: boolean
}) {
  const valid = validNickname(draft)
  const invalid = (draft.length > 0 || requested) && !valid
  const nickname = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (requested) nickname.current?.focus({ preventScroll: true })
  }, [requested])
  const [number, label] = steps[phase]

  return <header className="journey-header">
    <AnimatePresence initial={false} mode="wait">
      {account && account.name ? (
        <motion.div className="journey-greeting" key="greeting" initial={{ opacity: 0, y: reduced ? 0 : 7 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
          <p>Здравствуйте, <strong>{account.name}!</strong></p>
          <span><UserRound size={14} />Гостевой профиль · локально</span>
        </motion.div>
      ) : (
        <motion.form className="guest-form" key="nickname" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}
          onSubmit={(event) => { event.preventDefault(); confirm() }}>
          <label htmlFor="guest-nickname">Введите ваш никнейм</label>
          <div className="guest-form__row">
            <motion.input id="guest-nickname" ref={nickname} value={draft} maxLength={16} placeholder="Steve_01" spellCheck={false}
              autoComplete="off" autoCapitalize="off" aria-invalid={invalid} aria-describedby="nickname-hint"
              data-valid={valid ? '' : undefined} onChange={(event) => setDraft(event.target.value)} />
            <Action tone="primary" type="submit" className="nickname-submit" aria-label="Подтвердить никнейм" icon={valid ? <Check size={19} /> : <ArrowRight size={19} />} />
          </div>
          <p id="nickname-hint" className={invalid ? 'input-error' : ''} aria-live="polite">
            {valid ? 'Никнейм подходит' : '3–16 символов · латиница, цифры и _'}
          </p>
        </motion.form>
      )}
    </AnimatePresence>
    <div className="run-step" aria-label={'Этап ' + number + ' из 03 · ' + label}>
      <span className="run-step__label">{label}</span>
      <div className="run-step__count"><strong>{number}</strong><span> / 03</span></div>
      <div className="run-step__ticks" aria-hidden="true">{['01', '02', '03'].map((step) => <i key={step} data-filled={step <= number} />)}</div>
    </div>
  </header>
}

const finishLines = [
  'Почти готово!',
  'Ваш профиль, ваши настройки',
  'Всё самое интересное впереди',
]

export function FinishSequence({ nickname, active, reduced, saved, error, retry, back, complete }: {
  nickname: string; active: boolean; reduced: boolean; saved: boolean; error: string
  retry: () => void; back: () => void; complete: () => void
}) {
  const [step, setStep] = useState(0)
  const present = useIsPresent()
  const last = finishLines.length
  useEffect(() => {
    if (!active || !present || error || (step === last && !saved)) return
    const delay = reduced ? step === last ? 1_020 : 590 : step === last ? 1_780 : 1_300
    const timer = window.setTimeout(() => {
      if (step === last) complete()
      else setStep(step + 1)
    }, delay)
    return () => window.clearTimeout(timer)
  }, [active, complete, error, last, present, reduced, saved, step])
  const current = step < last ? finishLines[step] : saved ? 'Добро пожаловать в eekrCraft, ' + nickname + '!' : 'Сохраняем первоначальную настройку…'
  if (active && error) return <div className="finish-sequence finish-sequence--error">
    <p role="alert">{error}</p>
    <div><Action onClick={back}>К настройкам</Action><Action tone="primary" onClick={retry}>Повторить</Action></div>
  </div>
  return <div className="finish-sequence" role="status" aria-live="polite">
    {active && <AnimatePresence mode="wait">
      <motion.p key={step} initial={{ opacity: 0, scale: reduced ? 1 : .974, filter: reduced ? 'none' : 'blur(6px)' }}
        animate={{ opacity: 1, scale: 1, filter: 'blur(0px)' }}
        exit={{ opacity: 0, scale: reduced ? 1 : 1.018, filter: reduced ? 'none' : 'blur(6px)' }}
        transition={{ duration: reduced ? .12 : .32, ease: settle }}>{current}</motion.p>
    </AnimatePresence>}
  </div>
}
