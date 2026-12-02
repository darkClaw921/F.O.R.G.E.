# forge_sites::state::spawn_frames

Subscribe to matching CDP session events, acknowledge screencast frames and fan out via bounded4slot broadcast. Update top-level navigation state; frames above4MiB are dropped. Dependencies and wire context are documented in plugins/sites/src/state.rs.
