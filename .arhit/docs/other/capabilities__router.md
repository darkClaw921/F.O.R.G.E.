# capabilities::router

router(snapshot: Capabilities) -> axum::Router создает GET /api/capabilities. Handler клонирует небольшой immutable DTO и возвращает Json. В main маршруты объединяются после init всех плагинов, до fallback/Trace/auth/CSRF. Используется одинаково встроенным backend macOS-приложения и отдельным CLI. В remote-mode запрос Authorization: Bearer <token> обязателен. Без или с неверным токеном 401; верный токен 200 application/json. Модульные тесты проверяют контракт, disabled/failed/available состояния, невозможность available у отключенного плагина и правила доступа.
