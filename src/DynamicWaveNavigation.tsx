import { ChevronRight } from 'lucide-react'
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { KeyboardEvent } from 'react'
import { defaultRoute, sectionOrder, sections } from './NavigationController'
import type { Route, SectionId } from './NavigationController'
import { navigationWavePath } from './WaveMorphEngine'
import type { WaveBulge, WaveViewport } from './WaveMorphEngine'
import type { HomePreferences } from './homeSettings'

const closed = { center: 0, halfHeight: 0, reach: 0 }

function DynamicWave({ viewport, bulge, reduced, intensity }: {
  viewport: WaveViewport
  bulge: WaveBulge | null
  reduced: boolean
  intensity: number
}) {
  const path = useRef<SVGPathElement>(null)
  const current = useRef(closed)

  useLayoutEffect(() => {
    const element = path.current
    if (!element) return
    const target = bulge ?? { ...current.current, reach: 0 }
    if (current.current.reach < .05 && bulge) current.current = { ...bulge, reach: 0 }
    if (reduced) {
      current.current = target
      element.setAttribute('d', navigationWavePath(viewport, target))
      return
    }

    let frame = 0
    let previous = performance.now()
    const tick = (now: number) => {
      const time = Math.min(45, now - previous)
      previous = now
      const blend = 1 - Math.exp(-time / (35 + 48 * intensity))
      const currentBulge = current.current
      const distance = Math.max(...(['center', 'halfHeight', 'reach'] as const)
        .map((key) => Math.abs(currentBulge[key] - target[key])))
      if (distance < .34) {
        current.current = target
      } else {
        current.current = {
          center: currentBulge.center + (target.center - currentBulge.center) * blend,
          halfHeight: currentBulge.halfHeight + (target.halfHeight - currentBulge.halfHeight) * blend,
          reach: currentBulge.reach + (target.reach - currentBulge.reach) * blend,
        }
        frame = requestAnimationFrame(tick)
      }
      element.setAttribute('d', navigationWavePath(viewport, current.current))
    }
    element.setAttribute('d', navigationWavePath(viewport, current.current))
    frame = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(frame)
  }, [viewport, bulge, intensity, reduced])

  return <svg className="wave-nav__shape" focusable="false" aria-hidden="true"><path ref={path} /></svg>
}

export function DynamicWaveNavigation({ route, navigate, reduced, intensity, version, preferences }: {
  route: Route
  navigate: (route: Route) => void
  reduced: boolean
  intensity: number
  version: string
  preferences: HomePreferences
}) {
  const rail = useRef<HTMLElement>(null)
  const triggerRefs = useRef(new Map<SectionId, HTMLButtonElement>())
  const actionRefs = useRef(new Map<string, HTMLButtonElement>())
  const closeTimer = useRef<number | undefined>(undefined)
  const [viewport, setViewport] = useState({ width: 0, height: 0 })
  const [active, setActive] = useState<SectionId | null>(null)
  const [focusFirst, setFocusFirst] = useState(false)
  const waveViewport = useMemo(() => ({ ...viewport, amplitude: preferences.wave / 100 }), [preferences.wave, viewport])
  const flyoutSpeed = preferences.flyoutSpeed / 100

  useLayoutEffect(() => {
    const element = rail.current
    if (!element) return
    const resize = () => setViewport({ width: element.clientWidth, height: element.clientHeight })
    const observer = new ResizeObserver(resize)
    observer.observe(element)
    resize()
    return () => observer.disconnect()
  }, [])

  useLayoutEffect(() => {
    if (!focusFirst || !active) return
    actionRefs.current.get(sections[active].actions[0][0])?.focus()
    setFocusFirst(false)
  }, [active, focusFirst])

  useEffect(() => () => window.clearTimeout(closeTimer.current), [])

  const reveal = (id: SectionId) => {
    window.clearTimeout(closeTimer.current)
    setActive(id)
  }
  const close = (wait = 0) => {
    window.clearTimeout(closeTimer.current)
    if (wait > 0) closeTimer.current = window.setTimeout(() => setActive(null), wait)
    else setActive(null)
  }

  const primaryKey = (event: KeyboardEvent, id: SectionId) => {
    const index = sectionOrder.indexOf(id)
    if (event.key === 'ArrowRight') {
      event.preventDefault()
      reveal(id)
      setFocusFirst(true)
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const step = event.key === 'ArrowDown' ? 1 : -1
      const next = sectionOrder[(index + step + sectionOrder.length) % sectionOrder.length]
      triggerRefs.current.get(next)?.focus()
    } else if (event.key === 'Escape') {
      event.preventDefault()
      close()
    }
  }

  const actionKey = (event: KeyboardEvent, id: SectionId, index: number) => {
    if (event.key === 'Escape' || event.key === 'ArrowLeft') {
      event.preventDefault()
      triggerRefs.current.get(id)?.focus()
      close()
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const actions = sections[id].actions
      const step = event.key === 'ArrowDown' ? 1 : -1
      actionRefs.current.get(actions[(index + step + actions.length) % actions.length][0])?.focus()
    }
  }

  const actions = active ? sections[active].actions : null
  const bounds = active ? triggerRefs.current.get(active)?.getBoundingClientRect() : undefined
  const halfHeight = actions ? actions.length * 15 + 13 : 0
  const anchor = bounds ? bounds.top - (rail.current?.getBoundingClientRect().top ?? 0) + bounds.height / 2 : 0
  const center = Math.min(viewport.height - halfHeight, Math.max(halfHeight, anchor))
  const panelWidth = actions ? Math.max(...actions.map(([, label]) => label.length * 6.7 + 37), 151) : 0
  const reach = panelWidth + 16
  const open = !!(active && actions && bounds)
  const bulge = useMemo(() => open ? { center, halfHeight, reach } : null, [center, halfHeight, open, reach])

  const renderItem = (id: SectionId) => {
    const section = sections[id]
    const Icon = section.icon
    const open = active === id && bulge !== null
    return <li key={id} onPointerEnter={(event) => { if (event.pointerType === 'mouse') reveal(id) }}
      onPointerLeave={() => { if (!document.activeElement?.matches(':focus-visible')) close(85) }}>
      <button ref={(element) => { if (element) triggerRefs.current.set(id, element); else triggerRefs.current.delete(id) }}
        type="button" className="wave-nav__item" aria-label={section.title} title={section.title}
        aria-current={route.section === id ? 'page' : undefined} aria-expanded={open} aria-controls={open ? 'wave-actions' : undefined}
        onFocus={() => reveal(id)} onKeyDown={(event) => primaryKey(event, id)}
        onClick={() => navigate(defaultRoute(id))}>
        <Icon size={18} strokeWidth={1.7} aria-hidden="true" />
        <span>{section.title}</span>
      </button>
      {open && <div id="wave-actions" className="wave-nav__flyout" style={{ top: center - halfHeight, width: panelWidth }}
        onPointerEnter={() => reveal(id)} aria-label={section.title} role="group">
        {section.actions.map(([action, label], index) => <button type="button" key={action}
          ref={(element) => { if (element) actionRefs.current.set(action, element); else actionRefs.current.delete(action) }}
          style={{
            animationDelay: reduced ? undefined : `${(100 + intensity * 65 + index * 24) / flyoutSpeed}ms`,
            animationDuration: reduced ? undefined : `${185 / flyoutSpeed}ms`,
          }}
          aria-current={route.section === id && route.action === action ? 'page' : undefined}
          onKeyDown={(event) => actionKey(event, id, index)}
          onClick={() => {
            navigate({ section: id, action })
            triggerRefs.current.get(id)?.focus({ preventScroll: true })
            close()
          }}>{label}<ChevronRight size={13} strokeWidth={1.7} aria-hidden="true" /></button>)}
      </div>}
    </li>
  }

  return <aside ref={rail} className="wave-nav" data-tauri-drag-region
    onPointerLeave={() => { if (!document.activeElement?.matches(':focus-visible') || !rail.current?.contains(document.activeElement)) close(85) }}
    onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) close() }}>
    <DynamicWave viewport={waveViewport} bulge={bulge}
      reduced={reduced || preferences.bulge === 0} intensity={intensity * preferences.bulge / 100} />
    <button className="wave-nav__brand" type="button" title="На главную" aria-label="eekrCraft · На главную"
      onPointerEnter={() => close()} onClick={() => navigate(defaultRoute('home'))}>
      <span>eekr</span><span className="wave-nav__brand-end">Craft</span>
    </button>
    <nav aria-label="Разделы лаунчера" className="wave-nav__sections">
      <ul>{sectionOrder.filter((id) => id !== 'downloads').map(renderItem)}</ul>
    </nav>
    <div className="wave-nav__footer">
      <ul>{renderItem('downloads')}</ul>
      <button className="wave-nav__version" type="button" title="Обновления лаунчера"
        onPointerEnter={() => close()} onClick={() => navigate({ section: 'settings', action: 'updates' })}>
        <span>eekrCraft {version}</span><small>Обновления</small>
      </button>
    </div>
  </aside>
}
