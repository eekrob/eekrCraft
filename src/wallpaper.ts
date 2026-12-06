import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core'

export const bundledWallpapers = {
  default: { file: 'default.mp4', label: 'Общий фон' },
  light: { file: 'white.mp4', label: 'eekr Light' },
  forest: { file: 'forest.mp4', label: 'eekr Forest' },
  ocean: { file: 'ocean.mp4', label: 'eekr Ocean' },
  sunset: { file: 'sunset.mp4', label: 'eekr Sunset' },
} as const

type BundledWallpaper = keyof typeof bundledWallpapers
export type WallpaperSource = 'theme' | 'custom' | BundledWallpaper
export type CustomWallpaper = { file: string; name: string }

export type WallpaperPreferences = {
  enabled: boolean
  source: WallpaperSource
  custom: CustomWallpaper | null
  blur: number
  darken: number
  brightness: number
  saturation: number
  opacity: number
  speed: number
  scale: number
  sound: boolean
  economy: boolean
  transparentPanels: boolean
  panelOpacity: number
}

export const defaultWallpaper: WallpaperPreferences = {
  enabled: true,
  source: 'theme',
  custom: null,
  blur: 0,
  darken: 25,
  brightness: 100,
  saturation: 100,
  opacity: 85,
  speed: 100,
  scale: 100,
  sound: false,
  economy: false,
  transparentPanels: true,
  panelOpacity: 87,
}

export function themeWallpaper(theme: string): BundledWallpaper {
  return Object.hasOwn(bundledWallpapers, theme) ? theme as BundledWallpaper : 'default'
}

export const wallpaperFiles = {
  supported: isTauri() || import.meta.env.DEV,
  canImport: isTauri(),
  async resolve(source: BundledWallpaper | 'custom', custom: string | null) {
    if (isTauri()) {
      return convertFileSrc(await invoke<string>('wallpaper_path', { source, custom }))
    }
    if (source !== 'custom' && import.meta.env.DEV) {
      return '/src-tauri/resources/eekrlive/' + bundledWallpapers[source].file
    }
    throw new Error('Видеофоны доступны в настольном eekrCraft.')
  },
  import: () => invoke<CustomWallpaper | null>('pick_wallpaper'),
}
