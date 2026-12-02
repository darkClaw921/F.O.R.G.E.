# initTerminal__artifact_links

initTerminal подключает registerArtifactLinks после term.open и передаёт текущую сессию и origin активного терминального WebSocket. openArtifactPreview использует штатный apiFetch, чтобы сохранить авторизацию и маршрутизацию удалённой сессии. Ссылки на артефакты получают отдельный предпросмотр; HTTP-ссылки сохраняют обработчик Sites.
