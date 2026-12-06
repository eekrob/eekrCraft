import { useCallback, useMemo, useSyncExternalStore } from 'react'
import { defaultHome } from './homeSettings'
import { defaultWallpaper } from './wallpaper'

export const categories = ['runtime', 'design', 'performance', 'storage', 'integrations'] as const
export type Category = typeof categories[number]
export const themes = {
  graphite: ['eekr Graphite', '#242529', '#2c2e33', '#36393f', '#43454d', '#f2f2f2', '#a8abb4', '#ffffff', '#242529', '#81c784'],
  dark: ['eekr Dark', '#1b1d22', '#23262d', '#2c3039', '#3b414d', '#f3f5fa', '#a8b0bf', '#f8f9ff', '#252734', '#91bdf0'],
  light: ['eekr Light', '#e9ece8', '#f9faf7', '#f0f3ef', '#c8d1cb', '#222b25', '#526057', '#ffffff', '#222b25', '#81c784'],
  amoled: ['eekr AMOLED', '#08090b', '#15171a', '#202226', '#32343a', '#f5f6f7', '#a5a9ae', '#f8fafc', '#26282c', '#a5d6a7'],
  forest: ['eekr Forest', '#182a24', '#20382e', '#294239', '#3d594c', '#eff8f2', '#a7c2b2', '#f5faf4', '#20392c', '#9cdb9e'],
  ocean: ['eekr Ocean', '#192a3a', '#203649', '#2a4359', '#3b576e', '#edf7fc', '#a5bfce', '#f4faff', '#1d354a', '#88cde4'],
  violet: ['eekr Violet', '#2a2339', '#362c49', '#413655', '#59486f', '#f8f1ff', '#c2b0d1', '#faf7ff', '#39284c', '#ceb4f3'],
  sunset: ['eekr Sunset', '#352827', '#423331', '#503b38', '#664944', '#fff4ed', '#d2b2a8', '#fff8f1', '#4b302b', '#f0b495'],
} as const
export type Theme = keyof typeof themes | 'system'

export const accents = [
  ['По теме', 'theme'], ['Зелёный', '#81c784'], ['Мятный', '#a5d6a7'], ['Голубой', '#88cde4'],
  ['Сиреневый', '#ceb4f3'], ['Персиковый', '#f0b495'], ['Янтарный', '#e9c777'],
] as const

export const defaultPaths = {
  minecraft: '', profiles: '', mods: '', runtime: '',
}
export const integrations = {
  discord: 'Discord Rich Presence',
  updates: 'Автообновление лаунчера',
  autostart: 'Запуск вместе с системой',
  tray: 'Сворачивание в системный трей',
  downloadAlerts: 'Уведомления о завершении загрузок',
  updateAlerts: 'Уведомления об обновлениях',
} as const

export const performanceModes = {
  auto: ['Авто', 6], eco: ['Экономичный', 4], balanced: ['Сбалансированный', 6], max: ['Максимальный', 10],
} as const
export type PerformanceMode = keyof typeof performanceModes | 'manual'
export type RuntimeMode = 'managed' | 'system' | 'manual'
export const versionChoices = ['21', '17', '8'] as const
export type JavaVersion = typeof versionChoices[number]

export const recommendedSettings = {
  theme: 'graphite' as Theme,
  accent: 'theme' as string,
  animation: 70,
  particles: true,
  reduced: false,
  runtime: 'managed' as RuntimeMode,
  javaVersion: '21' as JavaVersion,
  javaPath: '',
  performance: 'auto' as PerformanceMode,
  memory: 6,
  jvm: '',
  paths: defaultPaths,
  integrations: { discord: true, updates: true, autostart: false, tray: false, downloadAlerts: true, updateAlerts: true },
  gameBehavior: 'keep' as 'keep' | 'minimize' | 'tray' | 'hide',
  restoreAfterPlay: true,
  updateChannel: 'stable' as 'stable' | 'beta' | 'nightly',
  updateIntervalMinutes: 60,
  servers: [] as { name: string; address: string }[],
  wallpaper: defaultWallpaper,
  commandHistory: [] as string[],
  home: defaultHome,
  reviewed: [] as Category[],
}
export type Settings = typeof recommendedSettings

export const loaders = {
  Vanilla: { description: 'Оригинальный Minecraft', versions: { '1.21.1': [], '1.20.1': [], '1.19.4': [], '1.16.5': [] } },
  Fabric: { description: 'Лёгкие и гибкие моды', versions: { '1.21.1': ['0.16.14', '0.16.10'], '1.20.1': ['0.16.14', '0.15.11'], '1.19.4': ['0.16.14'], '1.16.5': ['0.16.14'] } },
  Forge: { description: 'Классические модпаки', versions: { '1.21.1': ['52.0.28', '52.0.16'], '1.20.1': ['47.3.0', '47.2.0'], '1.16.5': ['36.2.42'] } },
  NeoForge: { description: 'Современные сборки', versions: { '1.21.1': ['21.1.172', '21.1.89'] } },
  Quilt: { description: 'Модульная платформа', versions: { '1.21.1': ['0.27.1', '0.26.4'], '1.20.1': ['0.27.1', '0.26.4'] } },
  OptiFine: { description: 'Графика и оптимизация', versions: { '1.20.1': ['HD U I6', 'HD U I5'], '1.19.4': ['HD U I4'], '1.16.5': ['HD U G8'] } },
} satisfies Record<string, { description: string; versions: Record<string, string[]> }>
export type Loader = keyof typeof loaders
export const profileIcons = ['box', 'compass', 'mountain', 'sparkles', 'trees', 'flame'] as const
export type ProfileIcon = typeof profileIcons[number]
export type Profile = {
  loader: Loader
  minecraft: string
  loaderVersion: string
  name: string
  icon: ProfileIcon
  autoJava: boolean
  source?: string
  description?: string
  accountId?: string | null
  javaPath?: string | null
  memory?: number | null
  jvm?: string | null
  width?: number | null
  height?: number | null
  fullscreen?: boolean
  favorite?: boolean
  category?: string
}
export const defaultProfile: Profile = {
  loader: 'Vanilla', minecraft: '1.21.1', loaderVersion: '', name: '', icon: 'box', autoJava: true,
}

export type Account = { kind: 'guest' | 'microsoft'; name: string; id?: string; skinUrl?: string | null }
export type Completion = { account: Account; profile: Profile | null }
export const validNickname = (name: string) => /^[A-Za-z0-9_]{3,16}$/.test(name)

export function javaForMinecraft(minecraft: string): JavaVersion {
  return minecraft.startsWith('1.21') ? '21' : minecraft === '1.16.5' ? '8' : '17'
}

export function loaderVersions(loader: Loader, version: string): string[] {
  const versions: Record<string, string[]> = loaders[loader].versions
  return versions[version] ?? []
}

export function useMedia(query: string) {
  const match = useMemo(() => window.matchMedia(query), [query])
  const subscribe = useCallback((onChange: () => void) => {
    match.addEventListener('change', onChange)
    return () => match.removeEventListener('change', onChange)
  }, [match])
  return useSyncExternalStore(subscribe, () => match.matches)
}

export function paletteFor(settings: Settings, darkSystem: boolean) {
  const key = settings.theme === 'system' ? darkSystem ? 'dark' : 'light' : settings.theme
  const [, fill, panel, well, line, text, muted, paper, ink, themeAccent] = themes[key]
  return { fill, panel, well, line, text, muted, paper, ink, themeAccent, accent: settings.accent === 'theme' ? themeAccent : settings.accent }
}
