import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Account, Completion, Loader, Profile, Settings } from './onboarding'

export type LocalProfile = Profile & { id: string; archived?: boolean; createdAt?: number; lastPlayedAt?: number | null; playSeconds?: number }
export type AppState = {
  settings: Settings
  defaultPaths: Settings['paths']
  completion: Completion | null
  profiles: LocalProfile[]
  accounts: Account[]
  microsoftLoginAvailable: boolean
  activeProfileId: string | null
  components: { name: string; stage: 'available' | 'deferred' }[]
}

export type HardwareInfo = {
  cpu: string | null
  logicalCores: number
  physicalCores: number | null
  memoryBytes: number
  availableMemoryBytes: number
  recommendedMemoryGiB: number
  maximumMemoryGiB: number
  gpus: { name: string; dedicatedMemoryBytes: number }[]
  disks: { name: string; mountPoint: string; totalBytes: number; availableBytes: number }[]
  gpuError: string | null
}

export type JavaInstallation = { path: string; version: string; major: number; architecture: string | null }
export type ManagedRuntime = { id: string; installation: JavaInstallation; size: number }
export type JavaDiscoveryProgress = { checked: number; total: number; found: number }
export type MinecraftVersionKind = 'release' | 'snapshot' | 'old_beta' | 'old_alpha'
export type MinecraftVersionManifest = {
  cached: boolean
  latest: { release: string; snapshot: string }
  versions: { id: string; type: MinecraftVersionKind; releaseTime: string }[]
}
export type InstallationReceipt = { verifiedAt: number }
export type GameInventory = { modFiles: string[]; worlds: string[] }
export type WindowStatus = { maximized: boolean; fullscreen: boolean }
export type WindowAction = 'minimize' | 'toggleMaximize' | 'toggleFullscreen' | 'exitFullscreen' | 'close'

const available = isTauri()

export function command<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  if (!available) return Promise.reject('Эта функция доступна в десктопном eekrCraft.')
  return invoke<T>(name, args)
}

export const desktop = {
  available,
  state: () => command<AppState>('get_app_state'),
  saveSettings: (settings: Settings) => command<AppState>('save_settings', { settings }),
  completeFirstRun: (account: Account, profile: Profile | null) =>
    command<AppState>('complete_first_run', { account, profile }),
  resetFirstRun: () => command<AppState>('reset_first_run'),
  saveProfile: (id: string | null, profile: Profile) =>
    command<AppState>('save_profile', { id, profile }),
  selectProfile: (id: string) => command<AppState>('select_profile', { id }),
  deleteProfile: (id: string) => command<AppState>('delete_profile', { id }),
  archiveProfile: (id: string, archived: boolean) => command<AppState>('archive_profile', { id, archived }),
  duplicateProfile: (id: string, name: string) => command<AppState>('duplicate_profile', { id, name }),
  importProfile: () => command<AppState | null>('import_profile'),
  exportProfile: (id: string) => command<boolean>('export_profile', { id }),
  microsoftLogin: (onProgress: (stage: string) => void) =>
    command<Account>('microsoft_login', { progress: new Channel(onProgress) }),
  cancelMicrosoftLogin: () => command<void>('cancel_microsoft_login'),
  openOfficialMinecraft: () => command<void>('open_official_minecraft'),
  addGuest: (name: string) => command<AppState>('add_guest_account', { name }),
  selectAccount: (id: string) => command<AppState>('select_account', { id }),
  removeAccount: (id: string) => command<AppState>('remove_account', { id }),
  hardware: () => command<HardwareInfo>('get_hardware'),
  gameInventory: () => command<GameInventory>('get_game_inventory'),
  prepareDirectories: (paths: Settings['paths']) =>
    command<Settings['paths']>('prepare_directories', { paths }),
  pickDirectory: (initial?: string) =>
    command<string | null>('pick_directory', { initial: initial || null }),
  discoverJava(onProgress?: (progress: JavaDiscoveryProgress) => void) {
    if (!available) return command<JavaInstallation[]>('discover_java')
    const progress = new Channel<JavaDiscoveryProgress>(onProgress)
    return command<JavaInstallation[]>('discover_java', { progress })
  },
  pickJava: () => command<JavaInstallation | null>('pick_java'),
  listManagedJava: () => command<ManagedRuntime[]>('list_managed_java'),
  installManagedJava: (major: number) => command<JavaInstallation>('install_java_runtime', { major }),
  removeManagedJava: (id: string) => command<void>('remove_managed_java', { id }),
  minecraftVersions: () => command<MinecraftVersionManifest>('minecraft_versions'),
  minecraftInstallation: (id: string) => command<InstallationReceipt | null>('minecraft_installation', { id }),
  createDownloadProfile: (minecraft: string, loader: Loader, loaderVersion: string) =>
    command<LocalProfile>('create_download_profile', { minecraft, loader, loaderVersion }),
  minecraftLoaderVersions: (loader: Loader, minecraft: string) =>
    command<string[]>('minecraft_loader_versions', { loader, minecraft }),
  openGameDirectory: () => command<void>('open_game_directory'),
  version: () => command<string>('app_version'),
  windowStatus: () => command<WindowStatus>('window_status'),
  windowAction: (action: WindowAction) => command<WindowStatus>('window_action', { action }),
  onStateChanged: (callback: (state: AppState) => void) =>
    listen<AppState>('launcher-state-changed', ({ payload }) => callback(payload)),
  onWindowChanged: (callback: (status: WindowStatus) => void) =>
    listen<WindowStatus>('launcher-window-changed', ({ payload }) => callback(payload)),
}
