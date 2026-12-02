# capabilities::Capabilities::new

new(remote_mode: bool, plugins: BTreeMap<&static str, PluginCapability>) -> Capabilities формирует независимый от AppState discovery DTO, добавляя product=devforge, api_version=1 и Cargo package version. Параметр plugins — снимок регистрации всех плагинов в текущем процессе. HTTP handler клонирует DTO; никаких дополнительных файлов или секретов не читает.
