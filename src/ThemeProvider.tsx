import type { CSSProperties, ReactNode } from 'react'
import { paletteFor } from './onboarding'

export function ThemeProvider({ palette, reduced, children }: {
  palette: ReturnType<typeof paletteFor>
  reduced: boolean
  children: ReactNode
}) {
  const { fill, panel, well, line, text, muted, paper, ink, accent, themeAccent } = palette
  const tokens = {
    '--journey-fill': fill, '--journey-panel': panel, '--journey-well': well, '--journey-line': line,
    '--journey-text': text, '--journey-muted': muted, '--journey-paper': paper, '--journey-ink': ink,
    '--journey-accent': accent, '--journey-theme-accent': themeAccent,
  } as CSSProperties
  return <div className="theme-provider" data-reduced={reduced || undefined} style={tokens}>{children}</div>
}
