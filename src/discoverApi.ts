import { Channel, invoke } from '@tauri-apps/api/core'

export type DiscoverKind = 'mod' | 'modpack' | 'shader' | 'resourcepack' | 'datapack'
export type DiscoverSort = 'relevance' | 'downloads' | 'follows' | 'newest' | 'updated'
export type DiscoverSearch = {
  kind: DiscoverKind
  query: string
  minecraft: string | null
  loader: string | null
  category: string | null
  environment: string | null
  license: string | null
  sort: DiscoverSort
  offset: number
}
export type ProjectHit = {
  project_id: string
  title: string
  description: string
  author: string
  downloads: number
  icon_url: string | null
  versions: string[]
  categories: string[]
  license: string | null
  latest_version: string | null
}
export type ProjectLink = { url: string; platform: string }
type Dependency = { project_id: string | null; version_id: string | null; file_name: string | null; dependency_type: string }
export type ProjectVersion = {
  id: string
  name: string
  version_number: string
  version_type: string
  date_published: string
  game_versions: string[]
  loaders: string[]
  changelog: string | null
  dependencies: Dependency[]
}
export type ProjectPage = {
  project: {
    id: string
    title: string
    slug: string
    description: string
    body: string
    project_type: string
    icon_url: string | null
    game_versions: string[]
    loaders: string[]
    license: { name: string; id: string; url: string | null }
    gallery: { url: string; title: string | null; description: string | null }[]
    source_url: string | null
    wiki_url: string | null
    donation_urls: ProjectLink[] | null
  }
  members: { user: { username: string }; role: string }[]
  versions: ProjectVersion[]
}
export type RecentProject = { id: string; title: string; kind: DiscoverKind }
export type InstalledProject = RecentProject & { version_id: string; version_number: string; path: string; previous_version: string | null }
export type DiscoverLibrary = {
  favorites: RecentProject[]
  history: RecentProject[]
  installed: InstalledProject[]
  worlds: string[]
  update_exclusions: string[]
}
export type InstallPlan = {
  id: string
  profile: string
  files: { filename: string; size: number; title: string; version: string; already_installed: boolean }[]
  optional: Dependency[]
}
export type TransferProgress = { file: string; completed: number; total: number; bytes: number; file_size: number }
export type DiscoverTransfer = {
  id: string
  label: string
  status: 'running' | 'succeeded' | 'failed' | 'cancelled'
  progress: TransferProgress | null
  error: string | null
}
type JobOptions = { jobId: string; onProgress: (progress: TransferProgress) => void }

export function transferFraction(progress: TransferProgress | null) {
  if (!progress?.total) return undefined
  const fraction = progress.file_size ? progress.bytes / progress.file_size : 0
  return Math.min(1, (progress.completed + fraction) / progress.total)
}

function jobArgs({ jobId, onProgress }: JobOptions) {
  const progress = new Channel<TransferProgress>()
  progress.onmessage = onProgress
  return { jobId, progress }
}

export const discoverApi = {
  search: (request: DiscoverSearch) =>
    invoke<{ hits: ProjectHit[]; total_hits: number; offset: number; limit: number }>('discover_search', { request }),
  project: (id: string, kind: DiscoverKind, minecraft: string | null = null, loader: string | null = null, recordView = true) =>
    invoke<ProjectPage>('discover_project', { id, kind, minecraft, loader, recordView }),
  plan: (profileId: string, id: string, kind: DiscoverKind, versionId: string | null, world: string | null, includeOptional: boolean) =>
    invoke<InstallPlan>('discover_plan', { profileId, id, kind, versionId, world, includeOptional }),
  install: (profileId: string, plan: string, job: JobOptions) =>
    invoke<void>('discover_install', { profileId, plan, ...jobArgs(job) }),
  cancel: (jobId: string) => invoke<void>('discover_cancel', { jobId }),
  transfers: () => invoke<DiscoverTransfer[]>('discover_transfers'),
  library: (profileId: string | null) => invoke<DiscoverLibrary>('discover_library', { profileId }),
  updates: (profileId: string, kind: DiscoverKind) =>
    invoke<{ entries: { path: string; version: ProjectVersion }[]; failures: number }>('discover_update_candidates', { profileId, kind }),
  skipUpdate: (profileId: string, id: string, excluded: boolean) =>
    invoke<void>('discover_skip_update', { profileId, id, excluded }),
  favorite: (item: RecentProject, favorite: boolean) => invoke<void>('discover_favorite', { item, favorite }),
  image: (url: string) => invoke<ArrayBuffer | number[]>('discover_image', { url }),
  openLink: (url: string) => invoke<void>('discover_open_link', { url }),
  importPack: (optionalFiles: boolean, job: JobOptions) =>
    invoke<string | null>('discover_import_pack', { optionalFiles, ...jobArgs(job) }),
  installPack: (id: string, versionId: string, optionalFiles: boolean, job: JobOptions) =>
    invoke<string>('discover_install_pack', { id, versionId, optionalFiles, ...jobArgs(job) }),
  exportPack: (profileId: string) => invoke<string | null>('discover_export_pack', { profileId }),
}
