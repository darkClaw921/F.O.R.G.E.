# Cargo.toml::sites_workspace

Workspace includes plugins/sites and devforge depends on forge-sites by path. Sites shares the leaf forge-cdp and forge-atomic crates while remaining independent of AppState and forge-meet; only its SitesHost trait crosses into the host. The root CDP comment now identifies both Meet and Sites as independent consumers. Dependency versions reuse existing workspace/CDP dependencies and Cargo.lock records the new plugin.
