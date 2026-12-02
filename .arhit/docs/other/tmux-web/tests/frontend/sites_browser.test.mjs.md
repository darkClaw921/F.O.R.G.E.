# tmux-web/tests/frontend/sites_browser.test.mjs

Real Chrome harness loading the production HTML/CSS and Sites modules with fixture-only APIs. Runs dark/light desktop1366 and mobile390, captures settled screenshots, checks uncaught exceptions and viewport bounds, and restores private browser profiles/processes. Uses an installed Chrome binary; no npm installation. The fixture contains no real user memory, browser profile, website or tmux input.
