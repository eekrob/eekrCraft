import { Box, CloudSun, Download, House, Map, PackageOpen, Play, Puzzle, Server, Settings2 } from 'lucide-react'
import { useCallback, useState } from 'react'

export const sections = {
  home: { title: 'Главная', icon: House, actions: [['overview', 'Обзор'], ['news', 'Новости'], ['activity', 'Недавняя активность']] },
  play: { title: 'Играть', icon: Play, actions: [['profiles', 'Игровые профили'], ['version', 'Скачать Minecraft'], ['launch', 'Запуск Minecraft'], ['doctor', 'Диагностика'], ['optimize', 'Оптимизация']] },
  packs: { title: 'Сборки', icon: Box, actions: [['library', 'Мои сборки'], ['create', 'Создать сборку'], ['import', 'Импортировать сборку'], ['catalog', 'Каталог сборок'], ['studio', 'Редактор конфигураций']] },
  mods: { title: 'Модификации', icon: Puzzle, actions: [['installed', 'Установленные'], ['catalog', 'Каталог модов'], ['updates', 'Обновления']] },
  shaders: { title: 'Шейдеры', icon: CloudSun, actions: [['installed', 'Установленные'], ['catalog', 'Каталог шейдеров']] },
  resources: { title: 'Ресурспаки', icon: PackageOpen, actions: [['installed', 'Установленные'], ['catalog', 'Каталог ресурспаков']] },
  worlds: { title: 'Миры', icon: Map, actions: [['library', 'Мои миры'], ['recent', 'Последний мир'], ['backups', 'Резервные копии']] },
  servers: { title: 'Серверы', icon: Server, actions: [['favorites', 'Избранное'], ['create', 'Добавить сервер']] },
  settings: { title: 'Настройки', icon: Settings2, actions: [['general', 'Общие'], ['accounts', 'Аккаунты и вход Microsoft'], ['design', 'Внешний вид'], ['wallpaper', 'Живые обои'], ['home', 'Главный экран'], ['runtime', 'Java и Runtime'], ['performance', 'Производительность'], ['storage', 'Хранилище'], ['integrations', 'Интеграции']] },
  downloads: { title: 'Загрузки', icon: Download, actions: [['active', 'Загрузки и история']] },
} as const

export type SectionId = keyof typeof sections
export type Route = { section: SectionId; action: string }
type Navigation = { route: Route; previous: Route[]; direction: 1 | -1 }
export const sectionOrder = Object.keys(sections) as SectionId[]
export const defaultRoute = (section: SectionId): Route => ({ section, action: sections[section].actions[0][0] })
export const routeTitle = ({ section, action }: Route) =>
  sections[section].actions.find(([id]) => id === action)?.[1] ?? sections[section].title

export function useNavigationController() {
  const [navigation, setNavigation] = useState<Navigation>({ route: defaultRoute('home'), previous: [], direction: 1 })

  const navigate = useCallback((route: Route) => {
    setNavigation((current) => {
      if (current.route.section === route.section && current.route.action === route.action) return current
      return { route, previous: [...current.previous.slice(-29), current.route], direction: 1 }
    })
  }, [])
  const back = () => {
    setNavigation((current) => {
      const route = current.previous.at(-1)
      return route ? { route, previous: current.previous.slice(0, -1), direction: -1 } : current
    })
  }

  return { ...navigation, navigate, back }
}
