import { ArrowDown, ArrowUp, Command, CornerDownLeft, Search } from 'lucide-react'
import { useEffect, useId, useRef, useState } from 'react'
import type { KeyboardEvent } from 'react'
import { defaultRoute } from './NavigationController'
import type { Route } from './NavigationController'
import './command.css'

export type LauncherCommand = {
  id: string
  title: string
  description?: string
  keywords?: string
  execute: () => void
}

const normalize = (value: string) => value.toLocaleLowerCase('ru').replaceAll('ё', 'е')

export function CommandPalette({ commands, recent, remember }: {
  commands: LauncherCommand[]
  recent: string[]
  remember: (id: string) => void
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  const input = useRef<HTMLInputElement>(null)
  const listId = useId()
  const titleId = useId()
  const [query, setQuery] = useState('')
  const [selection, setSelection] = useState(0)
  const terms = normalize(query).trim().split(/\s+/).filter(Boolean)
  const remembered = terms.length === 0
    ? recent.map((id) => commands.find((command) => command.id === id)).filter((command) => command !== undefined)
    : []
  const visible = [
    ...remembered,
    ...commands.filter((command) => {
      if (remembered.includes(command)) return false
      const text = normalize([command.title, command.description, command.keywords].join(' '))
      return terms.every((term) => text.includes(term))
    }),
  ]
  const active = visible[Math.min(selection, Math.max(visible.length - 1, 0))]

  const open = () => {
    if (!dialog.current || dialog.current.open) return
    setQuery('')
    setSelection(0)
    dialog.current.showModal()
    input.current?.focus()
  }

  useEffect(() => {
    const shortcut = (event: globalThis.KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey
        || event.repeat || event.isComposing || (event.code !== 'KeyK' && event.key.toLowerCase() !== 'k')) return
      event.preventDefault()
      if (dialog.current?.open) dialog.current.close()
      else open()
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [])

  const run = (command: LauncherCommand) => {
    dialog.current?.close()
    remember(command.id)
    command.execute()
  }

  const handleKeys = (event: KeyboardEvent<HTMLInputElement>) => {
    if (!active || event.nativeEvent.isComposing) return
    if (event.key === 'Enter') {
      event.preventDefault()
      run(active)
      return
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    const direction = event.key === 'ArrowDown' ? 1 : -1
    const index = (visible.indexOf(active) + direction + visible.length) % visible.length
    setSelection(index)
    document.getElementById(listId + '-' + visible[index].id)?.scrollIntoView({ block: 'nearest' })
  }

  return <>
    <button className="shell-icon-button shell-command-open" type="button" aria-label="Командная палитра"
      title="Командная палитра (Ctrl+K)" onClick={open}>
      <Command size={17} aria-hidden="true" />
    </button>
    <dialog ref={dialog} className="command-palette" aria-labelledby={titleId}
      onClick={(event) => { if (event.target === event.currentTarget) dialog.current?.close() }}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.preventDefault()
          event.stopPropagation()
          dialog.current?.close()
        }
      }}>
      <div className="command-palette__panel">
        <h2 id={titleId}>Команды</h2>
        <div className="command-palette__input">
          <Search size={18} aria-hidden="true" />
          <input ref={input} role="combobox" aria-label="Поиск команд" aria-autocomplete="list" aria-expanded="true"
            aria-controls={listId} aria-activedescendant={active ? listId + '-' + active.id : undefined}
            autoComplete="off" autoCorrect="off" spellCheck={false} placeholder="Найти команду"
            value={query} onChange={(event) => { setQuery(event.target.value); setSelection(0) }} onKeyDown={handleKeys} />
          <kbd>Esc</kbd>
        </div>
        {visible.length === 0 && <p className="command-palette__empty" role="status">Команды не найдены.</p>}
        <ul className="command-palette__choices" id={listId} role="listbox" aria-label="Команды">
          {visible.map((command, index) => <li key={command.id} id={listId + '-' + command.id} role="option"
            aria-selected={command === active} onPointerMove={() => setSelection(index)} onClick={() => run(command)}>
            <span><strong>{command.title}</strong>{command.description && <small>{command.description}</small>}</span>
            {remembered.includes(command) && <small className="command-palette__recent">Недавняя</small>}
          </li>)}
        </ul>
        <footer className="command-palette__keys" aria-hidden="true">
          <span><ArrowUp size={13} /><ArrowDown size={13} />· Навигация</span>
          <span><CornerDownLeft size={14} />· Открыть</span>
        </footer>
      </div>
    </dialog>
  </>
}

export function LauncherCommandMenu({ recent, remember, navigate, profileName, openGameFolder, launchLast }: {
  recent: string[]
  remember: (id: string) => void
  navigate: (route: Route) => void
  profileName?: string
  openGameFolder?: () => void
  launchLast?: () => void
}) {
  const command = (id: string, title: string, route: Route, keywords?: string): LauncherCommand =>
    ({ id, title, keywords, execute: () => navigate(route) })
  const commands = [
    command('create-profile', 'Создать игровой профиль', { section: 'play', action: 'new' }, 'Minecraft сборка'),
    command('modrinth', 'Открыть Modrinth', { section: 'mods', action: 'catalog' }, 'каталог искать моды'),
    command('mod-updates', 'Обновления модификаций', { section: 'mods', action: 'updates' }, 'проверить обновления модов'),
    command('java', 'Открыть настройки Java', { section: 'settings', action: 'runtime' }, 'JVM Runtime'),
    command('theme', 'Изменить тему', { section: 'settings', action: 'design' }, 'цвет оформление'),
    command('live', 'Настроить живые обои', { section: 'settings', action: 'wallpaper' }, 'видео фон eekrLive'),
    command('home-layout', 'Настроить главный экран', { section: 'settings', action: 'home' }, 'амплитуда волна блоки меню'),
    command('downloads', 'Открыть менеджер загрузок', defaultRoute('downloads'), 'скачивания'),
    command('backups', 'Резервные копии миров', { section: 'worlds', action: 'backups' }, 'eekrVault backup восстановление'),
    command('account', 'Сменить аккаунт', { section: 'settings', action: 'accounts' }, 'Microsoft гость вход'),
    command('doctor', 'Открыть диагностику запуска', { section: 'play', action: 'doctor' }, 'eekrDoctor консоль лог ошибки'),
    command('launcher-updates', 'Обновления eekrCraft', { section: 'settings', action: 'updates' }, 'новая версия eekrUpdate'),
  ]
  if (openGameFolder) {
    commands.push({
      id: 'game-folder', title: 'Открыть игровую папку', keywords: 'файлы проводник директория',
      execute: openGameFolder,
    })
  }
  if (profileName) {
    commands.unshift(
      {
        id: 'play-profile', title: 'Запустить Minecraft', description: profileName, keywords: 'играть последний профиль',
        execute: launchLast ?? (() => navigate({ section: 'play', action: 'launch' })),
      },
      {
        id: 'edit-profile', title: 'Открыть выбранный профиль', description: profileName, keywords: 'сборка изменить',
        execute: () => navigate({ section: 'play', action: 'edit' }),
      },
    )
  }
  return <CommandPalette commands={commands} recent={recent} remember={remember} />
}
