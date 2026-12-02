# openArtifactPreview

Открывает вкладку синхронно по жесту, отключает opener, делает POST через apiFetch с session, origin и path и проверяет, что URL просмотра остался у текущего origin под /terminal-preview/. Ошибка закрывает пустую вкладку и показывается пользователю.
