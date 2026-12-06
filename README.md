<p align="center"><img src="src-tauri/icons/128x128.png" width="100" alt="Логотип eekrCraft"></p>

# eekrCraft

eekrCraft — независимый настольный лаунчер Minecraft: Java Edition с ядром на Rust и интерфейсом Tauri 2. Основная сборка предназначена для Windows x64.

![Главный экран eekrCraft](docs/images/home.png)

## Установка

1. Откройте страницу релизов и скачайте `eekrCraft-Setup.exe` для Windows x64. [GitHub Releases](https://github.com/eekrob/eekrCraft/releases)
2. Запустите Setup и выберите параметры установки. При отсутствии WebView2 установщик предложит загрузить его.
3. Пройдите First Run. Гостевой аккаунт даёт доступ к настройкам, профилям и каталогу. Для запуска Minecraft требуется Microsoft-аккаунт с подтверждённым правом доступа к Java Edition.

Кнопка «Скачать Minecraft» на главной открывает каталог Mojang. Выберите версию и загрузчик. Для обычной игры оставьте Vanilla. eekrCraft скачает файлы и создаст профиль. Статус входа и кнопка Microsoft находятся на главной и в разделе «Настройки → Аккаунты и вход Microsoft».

Нужны Windows x64, WebView2 и свободное место для выбранных профилей. Java и файлы Minecraft устанавливаются отдельно внутри лаунчера. Подпись пакета обновления проверяет eekrUpdate. Authenticode-подпись Windows в текущих сборках отсутствует, поэтому SmartScreen может показать уведомление об издателе.

## Возможности Core Update

- First Run, шрифт Unbounded, темы, процедурные волны, частицы, Command Palette и настраиваемая главная страница.
- eekrLive с пятью встроенными видео, импортом собственного MP4/WebM и настройками изображения и воспроизведения.
- Независимые игровые профили, поиск, архивирование, привязка аккаунта и отдельные папки миров, модов и ресурсов. Настройки и профили сохраняются в SQLite.
- Установка и проверка файлов Minecraft и Java, управление Runtime, каталог версий Mojang, Vanilla, Fabric, Forge, NeoForge и Quilt.
- eekrDiscover на основе Modrinth, совместимые версии, просмотр обязательных зависимостей, установка, проверка обновлений и работа с `.mrpack`.
- Импорт профилей Minecraft Launcher, Prism и MultiMC, редактор JSON и Java properties со снимком предыдущей версии, локальная библиотека PNG-скинов.
- Локальные гостевые аккаунты и вход Microsoft с PKCE. Данные сессии обновления хранятся в системном хранилище учётных данных.
- Диагностика, журналы Minecraft, ярлыки запуска профилей и резервные копии миров с восстановлением в отдельную папку.
- eekrUpdate с каналами Stable, Beta и Nightly и обязательной проверкой подписи выпуска.

Лицензированный запуск в опубликованной сборке зависит от одобренного Client ID проекта. Шаблон конфигурации и последовательность регистрации приведены в документации. Сводка проверок и ограничений есть в описании релиза. [Microsoft OAuth](docs/microsoft.md) · [Журнал изменений](CHANGELOG.md)

## Разработка

Нужны Node.js 24 LTS, Rust stable для MSVC версии 1.94 или новее, Microsoft C++ Build Tools, Windows SDK и WebView2. [Требования Tauri](https://v2.tauri.app/start/prerequisites/#windows)

```powershell
npm ci
npm run tauri dev
./scripts/check-windows.ps1
npm run tauri build -- --ci -- --locked
./scripts/collect-windows-release.ps1
```

`npm run dev` открывает браузерное представление интерфейса. Системные команды доступны в нативном WebView. Инструкции по пакетам, каналам обновлений и безопасной публикации приведены отдельно. [Архитектура](docs/architecture.md) · [Публикация](docs/releases.md) · [Вклад в проект](CONTRIBUTING.md)
