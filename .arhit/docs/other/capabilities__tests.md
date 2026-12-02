# capabilities::tests

Модуль тестирования native discovery API: contract_distinguishes_disabled_failed_and_available проверяет поля и три состояния; disabled_plugin_cannot_be_available проверяет нормализацию; remote_discovery_requires_bearer проверяет 401 без/с неверным токеном и JSON 200 с верным; localhost_discovery_preserves_legacy_access проверяет неизменный локальный доступ. Используются axum Router и настоящий host bearer_auth через tower ServiceExt. Сетевые порты и внешние процессы не требуются.
