export const homeRegions = {
  profile: 'Игровой профиль',
  activity: 'Игровая статистика',
  news: 'Новости',
  worlds: 'Недавние миры',
  actions: 'Быстрые действия',
} as const

export type HomeRegion = keyof typeof homeRegions
export type HomePreferences = {
  order: HomeRegion[]
  showNews: boolean
  showActivity: boolean
  showWorlds: boolean
  sidebar: number
  wave: number
  bulge: number
  flyoutSpeed: number
}

export const defaultHome: HomePreferences = {
  order: ['profile', 'activity', 'news', 'worlds', 'actions'],
  showNews: true,
  showActivity: true,
  showWorlds: true,
  sidebar: 100,
  wave: 100,
  bulge: 100,
  flyoutSpeed: 100,
}
