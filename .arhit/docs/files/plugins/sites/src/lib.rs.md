# plugins/sites/src/lib.rs

Optional forge-sites plugin lifecycle. init accepts SitesConfig and Arc<dyn SitesHost> without depending on AppState; register_routes merges authenticated-host router additions, spawn_workers starts correlated task observation, shutdown cancels streams and closes only owned browser targets/process. The host must register before its auth middleware and gate all lifecycle calls when disabled. No model calls, server startup browser launch, or user browser profile reuse.
