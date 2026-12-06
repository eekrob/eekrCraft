# Microsoft OAuth для eekrCraft

1. Зарегистрируйте публичное приложение в Microsoft Entra для личных Microsoft-аккаунтов. В разделе Authentication добавьте платформу **Mobile and desktop applications** с адресом `http://localhost`. Лаунчер слушает временный порт на локальном loopback.
2. Используйте Application (client) ID зарегистрированного приложения. Для десктопного PKCE-потока секрет приложения не требуется.
3. Запросите доступ приложения к Minecraft Services, указав собственный Client ID. Если Minecraft Services возвращает HTTP 403, проверьте статус допуска. [Форма допуска Minecraft API](https://aka.ms/mce-reviewappid)
4. Для локальной сборки задайте `$env:EEKR_MICROSOFT_CLIENT_ID = 'ваш-application-client-id'` перед запуском Tauri. Для релиза задайте переменную репозитория `EEKR_MICROSOFT_CLIENT_ID` перед сборкой.
5. Проверьте вход под личным аккаунтом с правом на Java Edition. Отдельно проверьте отказ для аккаунта без права, отмену и повторный вход.

Rust реализует PKCE и проверяет состояние перенаправления, обменивает токены Microsoft → Xbox Live → XSTS → Minecraft Services, проверяет доступ и получает игровой профиль. Токен обновления сохраняется в системном хранилище. [OAuth Microsoft для десктопа](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow)
