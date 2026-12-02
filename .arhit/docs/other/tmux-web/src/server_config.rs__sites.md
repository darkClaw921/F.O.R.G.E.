# tmux-web/src/server_config.rs::sites

ServerConfig.sites is an optional serde bool; EffectiveConfig.sites_enabled follows the existing plugin opt-in resolution using CLI sites, file sites=true and truthy DEVFORGE_SITES. Default remains false and old config files omit the new field. New tests prove independent CLI/file/environment enabling and no accidental activation of adjacent plugins.
