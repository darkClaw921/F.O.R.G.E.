# forge_sites::state::send_batch

Send new intent or retry an explicitly identified pending batch using its original URL/context/screenshot. Validate identity through host, retain pending failures, checkpoint current editor only if its context matches submitted batch, and retain history below3MiB. Dependencies and wire context are documented in plugins/sites/src/state.rs.
