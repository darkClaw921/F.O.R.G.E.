# capabilities::PluginCapability::new

new(enabled: bool, available: bool) -> PluginCapability нормализует снимок одного плагина: available сохраняется только при enabled=true. Параметры поступают из effective-config и Option состояния после init/register_routes. Позволяет различать disabled, failed и available без передачи внутренних ошибок клиенту.
