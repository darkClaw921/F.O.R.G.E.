# SitesHostAdapter

Host implementation of forge_sites::host::SitesHost, constructed with a cheap AppState clone only when --sites is enabled. It holds a serialized delivery gate and bounded in-memory correlation markers (512). Inventory is read from the shared OS/tmux runtime probe, never guessed by cwd, URL, Claude-specific heuristics or the later active pane. Each origin stores session, physical %pane_id, pane root PID and root-start/agent-PID/agent-start fingerprint. Missing or ambiguous native identities are excluded. No CLI or model process is owned or started.
