# forge_sites::state::spawn_workers

Poll only lightweight origin/sent-task handles every2seconds. On confirmed associated completion mark history completed and reload only when no new edit/comment draft exists; otherwise expose pending_reload. Dependencies and wire context are documented in plugins/sites/src/state.rs.
