# tmux-web/src/main.rs::sites_lifecycle

When effective Sites opt-in is true, creates SitesHostAdapter and the leaf forge-sites state, registers plugin HTTP/WS routes and remote-dispatch middleware before the global bearer/CSRF layers, and starts lightweight lifecycle workers. Browser creation remains lazy inside the plugin. Init failure logs a warning and preserves the rest of FORGE. Graceful shutdown invokes forge_sites::shutdown. Without opt-in, plugin routes are absent and status returns404.
