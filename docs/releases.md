# Выпуск eekrCraft для Windows

## Подпись Tauri Updater

Для нового проекта создайте ключ из корня проекта и укажите надёжный пароль. Храните зашифрованный файл вне рабочей копии. [Документация Tauri Updater](https://v2.tauri.app/plugin/updater/)

```powershell
& './node_modules/.bin/tauri.cmd' signer generate -w 'C:\private\eekrcraft-updater.key'
```

Скопируйте публичную часть из `.pub` в `plugins.updater.pubkey` внутри `src-tauri/tauri.windows.conf.json`. В GitHub Settings → Secrets and variables → Actions создайте `TAURI_SIGNING_PRIVATE_KEY` со всем содержимым приватного файла и `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` с паролем. Защищённую копию ключа храните отдельно. Подпись Authenticode оформляется через Windows-сертификат и настраивается отдельно.

## Каналы

| Канал | Запуск | Тег |
|---|---|---|
| Stable | Тег или ручной запуск `release.yml` | `v0.2.0` |
| Beta | Ручной запуск `beta.yml` | `v0.2.0-beta.2` |
| Nightly | `nightly.yml` собирает `develop` | `v0.2.1-nightly.20261206000000` |

Все релизные задания выполняют TypeScript, `cargo fmt`, `cargo check`, Clippy, тесты Rust и полную сборку NSIS. Релиз содержит `eekrCraft-Setup.exe`, `eekrCraft-Setup.exe.sig`, `latest.json` и `SHA256SUMS.txt`. Манифест ссылается на тот же Setup, который скачивает пользователь.

Для подписанной локальной сборки передайте секреты процессу через переменные окружения и выполните `./scripts/prepare-windows-release.ps1 -Tag v0.2.0-beta.2`. Проверьте Setup и сохранение данных при переходе со старой версии. После публикации сравните SHA-256 скачанного Setup и убедитесь, что Beta и Nightly видны только своим каналам.
