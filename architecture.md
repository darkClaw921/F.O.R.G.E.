# Архитектура FORGE

Основной сервер — Rust Cargo workspace. Структура workspace и обзор продукта описаны в [README](README.md); подробный граф кода и документация элементов доступны через `arhit context`, `arhit arch show` и `arhit explain`.

## Сервер и границы плагинов

- [tmux-web/src/main.rs](tmux-web/src/main.rs) собирает состояние сервера, HTTP/WebSocket маршруты, подключаемые плагины и общие middleware авторизации/CSRF.
- [tmux-web/src/echo_host.rs](tmux-web/src/echo_host.rs) адаптирует состояние хоста к trait [HostApi](plugins/echo-host-api/src/lib.rs); Echo не зависит от AppState напрямую.
- [tmux-web/src/ws.rs](tmux-web/src/ws.rs) соединяет терминальные клиенты с PTY и tmux через бинарные WebSocket сообщения и управляющие JSON сообщения изменения размера.

## Обнаружение нативными клиентами

[tmux-web/src/capabilities.rs](tmux-web/src/capabilities.rs) определяет сериализуемый снимок `Capabilities`, пару `PluginCapability` и маршрутизатор `router(snapshot)`. `GET /api/capabilities` сообщает идентичность `devforge`, версию native-протокола, релиз backend, remote-mode и доступность плагинов.

`main` формирует снимок после всех инициализаций плагинов. Поле `enabled` отражает конфигурацию, `available` — успешную регистрацию маршрутов; Echo обязателен, остальные плагины включаются конфигурацией. Маршрут объединяется до общих middleware и следует тем же правилам Bearer-аутентификации, что остальные API. Публичный `/healthz` сохраняет отдельный контракт проверки доступности.

Нативное Apple-приложение находится в отдельном репозитории `/Users/igorgerasimov/codexWorkspace/forge` и обращается к этим HTTP/WebSocket интерфейсам. Хранилища и выполнение процессов остаются на сервере Mac.

## Нативные уведомления и APNs

[NativePush](tmux-web/src/native_push/mod.rs) объединяет поток resident-клиентов и независимую APNs очередь с приватным состоянием, дедупликацией, конфигурацией и bounded delivery. [Модели](tmux-web/src/native_push/models.rs) описывают стабильный hostId, устройства, источники событий и типизированные session/chat targets с createdAt. [Хранилище](tmux-web/src/native_push/store.rs) атомарно сохраняет0600 данные устройств, хеши registration secrets и очередь.

[Маршруты](tmux-web/src/native_push/routes.rs) предоставляют `/api/native/push/status`, регистрацию/удаление устройств, reload приватной конфигурации и `/ws/native/notifications`. Собственный Bearer guard требует paired-host token даже в legacy localhost-mode. [Транспорт](tmux-web/src/native_push/transport.rs) загружает локальный PKCS8 P8, выбирает отдельные sandbox/production P8 credential slots, кеширует ES256 JWT по signing scope и отправляет HTTP/2 через отдельные пулы каждой среды/reload-ревизии на общем reqwest/rustls, без OpenSSL. Flat legacy key допускается только при явном legacyBothEnvironments.

[Мосты событий](tmux-web/src/native_push/events.rs) используют подтверждённые attention/journal completion, Echo AssistantDone и входящие не заглушённые сообщения Telegram/VK/Bitrix с точными account/portal/session идентификаторами. Public broadcast boundary сохраняет независимость плагинов от AppState. Существующая browser Web Push подсистема остаётся отдельной. [Профильные тесты](tmux-web/src/native_push/tests.rs) используют синтетические ключи, временные файлы, axum oneshot и injected APNs transport.

## Git history repository discovery

[Git metadata](tmux-web/src/git.rs) runs read-only log/show processes directly from the requested session cwd and delegates nearest repository and .git-file discovery to Git. It intentionally bypasses the generic Beads/TODO root resolver, whose ancestor .beads preference belongs to task-store grouping. Existing metadata parsing, optional time bounds and graceful nonrepository responses remain in this module. Synthetic loose-object fixtures exercise nested cwd and git-file discovery independently of user repositories.


### Sites input acceptance — 2026-11-05

`SitesState::action` now forwards optional mouse modifier bits to CDP using the existing keyboard default0/min15 policy. The dedicated Chromium fixture proves Ctrl/Meta/Shift reach real DOM events; omitted modifiers retain plain-click behavior and high values are bounded. Full Sites4/4 and host bridge9/9 isolated gates pass. Root owns live enable/GUI/package acceptance; no user profile or real agent delivery was exercised. See arhit `sites-backend-live-verification-20261105`.


### Sites web pointer modifiers — 2026-11-05

`createSitesView` forwards current DOM mouse modifier bits across pointerpress/move/release/cancel/wheel with the same CDP bitset as native/server. A fieldless pointer cancellation uses the last observed drag mask; ordinary released modifiers become0. Existing actualChrome UI harness now checks emitted socket behavior in all3themes (36checks each) and waits for the decoded remote frame before selection. JSsyntax and7Sites unit gates pass. See arhit `sites-web-pointer-modifiers-20261105`.


### Sites responsive DOM selection — 2026-11-05

After viewport metrics change, `SitesState::action` refreshes cached DOM selection through the existing private editor state before returning/broadcasting Preview. Actual geometry and computed styles follow responsive reflow; edits/history/drafts/manual regions retain prior semantics. The isolated Chromium regression failed760vs390 before correction and now passes returned/broadcast metadata, edit preservation and desktop restoration (fullSites4/4). See arhit `sites-responsive-selection-refresh-20261105`; root owns finalr3live acceptance.
