# tmux-web/tests/frontend/sites_api.test.mjs

Node behavior assertions over the actual API module with a fixture fetch transport: remote server query routing, removal of proxy server from opening JSON, server-qualified IDs, remote send endpoint, optional batch_id for retry, content payload, HTTP409 pane candidates, errors, 204 close and archived-history routing. Guards against silently delivering a remote task through the local API.
