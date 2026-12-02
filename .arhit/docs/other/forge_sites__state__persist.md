# forge_sites::state::persist

Serialize private bounded preview/history JSON behind a global write mutex. Use forge-atomic0600 write rather than exposing history in static assets. Dependencies and wire context are documented in plugins/sites/src/state.rs.
