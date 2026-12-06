import { ArrowDown, ArrowLeft, ArrowRight, Check, ChevronDown } from 'lucide-react'
import { motion } from 'motion/react'
import { useEffect, useId, useRef, useState } from 'react'
import type { ButtonHTMLAttributes, ReactNode } from 'react'

type ActionProps = ButtonHTMLAttributes<HTMLButtonElement> & { tone?: 'primary' | 'secondary' | 'quiet'; icon?: ReactNode; end?: ReactNode }
export function Action({ tone = 'secondary', icon, end, className = '', children, ...button }: ActionProps) {
  return <button type="button" className={'journey-button journey-button--' + tone + ' ' + className} {...button}>
    {icon}{children}{end}
  </button>
}

export function Toggle({ label, checked, onChange, description }: { label: string; checked: boolean; onChange: (checked: boolean) => void; description?: string }) {
  return <label className="control-switch">
    <span><strong>{label}</strong>{description && <small>{description}</small>}</span>
    <input type="checkbox" role="switch" checked={checked} onChange={(event) => onChange(event.target.checked)} />
    <span className="control-switch__track" aria-hidden="true"><span /></span>
  </label>
}

export function Range({ label, value, min, max, unit, onChange }: { label: string; value: number; min: number; max: number; unit: string; onChange: (value: number) => void }) {
  const id = useId()
  return <div className="control-range">
    <span><label htmlFor={id}><strong>{label}</strong></label><output htmlFor={id}>{value} {unit}</output></span>
    <input id={id} type="range" min={min} max={max} value={value}
      style={{ backgroundSize: (value - min) / (max - min) * 100 + '% 100%' }}
      onChange={(event) => onChange(event.target.valueAsNumber)} />
    <small aria-hidden="true"><span>{min} {unit}</span><span>{max} {unit}</span></small>
  </div>
}

export function Choice({ label, options, value, onChange }: { label: string; options: { value: string; label: string }[]; value: string; onChange: (value: string) => void }) {
  const [open, setOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement>(null)
  const menu = useRef<HTMLDivElement>(null)
  const id = useId()
  const selected = Math.max(0, options.findIndex((option) => option.value === value))
  useEffect(() => {
    if (!open) return
    const closeOutside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false)
    }
    window.addEventListener('pointerdown', closeOutside)
    menu.current?.querySelectorAll('button')[selected]?.focus()
    return () => window.removeEventListener('pointerdown', closeOutside)
  }, [open, selected])
  const close = () => {
    setOpen(false)
    trigger.current?.focus()
  }
  return <div className="control-field control-choice" ref={root} onBlur={(event) => {
    if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false)
  }}>
    <span id={id}>{label}</span>
    <button className="control-choice__trigger" type="button" ref={trigger}
      aria-haspopup="listbox" aria-labelledby={id + ' ' + id + '-value'} aria-expanded={open} aria-controls={open ? id + '-menu' : undefined}
      onClick={() => setOpen(!open)}
      onKeyDown={(event) => {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault()
          setOpen(true)
        }
      }}>
      <span id={id + '-value'}>{options[selected]?.label}</span><ChevronDown size={16} aria-hidden="true" />
    </button>
    {open && <motion.div className="control-choice__menu" id={id + '-menu'} aria-labelledby={id} role="listbox" ref={menu}
      initial={{ opacity: 0 }} animate={{ opacity: 1 }} onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.stopPropagation()
          close()
        }
        const keys = ['ArrowDown', 'ArrowUp', 'Home', 'End']
        if (!keys.includes(event.key)) return
        const buttons = [...event.currentTarget.querySelectorAll('button')]
        const index = buttons.indexOf(document.activeElement as HTMLButtonElement)
        const next = event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1
          : (index + (event.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length
        event.preventDefault()
        buttons[next]?.focus()
      }}>
      {options.map((option) => <button key={option.value} type="button" role="option" aria-selected={value === option.value}
        onClick={() => { onChange(option.value); close() }}>{option.label}{value === option.value && <Check size={15} />}</button>)}
    </motion.div>}
  </div>
}

export function JourneyActions({ back, skip, next, nextLabel = 'Продолжить', nextType, disabled }: {
  back: () => void; skip?: () => void; next?: () => void; nextLabel?: string; nextType?: 'submit'; disabled?: boolean
}) {
  return <footer className="journey-actions">
    <Action onClick={back} icon={<ArrowLeft size={17} />}>Назад</Action>
    <div>{skip && <Action tone="quiet" onClick={skip}>Пропустить {nextType ? 'профиль' : 'настройку'}</Action>}
      <Action tone="primary" type={nextType} onClick={next} disabled={disabled} end={<ArrowRight size={17} />}>{nextLabel}</Action></div>
  </footer>
}

export const demoIcon = <ArrowDown size={16} aria-hidden="true" />
