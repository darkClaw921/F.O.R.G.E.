# capabilities::PluginCapability

Сериализуемая пара enabled/available одного плагина. new(enabled, available) принимает намерение включения и результат успешной инициализации; available принудительно false при enabled=false. Используется в snapshot main: Echo обязателен и доступен после успешного init; opt-in плагины используют флаги EffectiveConfig и Option состояния после register_routes. Отличает отключение (false/false), ошибку init (true/false) и регистрацию (true/true). Наличие маршрутов не гарантирует внешнюю авторизацию или установленный CLI: это проверяется профильными API плагина.
