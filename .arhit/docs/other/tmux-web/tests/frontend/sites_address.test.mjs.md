# tmux-web/tests/frontend/sites_address.test.mjs

Node regression suite for empty Sites address opening. Executes actual submitSiteAddress with deferred open and mutates the original context object while awaiting; original session/origin remain pinned. Existing-preview path navigates through its pinned handler and does not read terminal context. Missing-session and unsafe-protocol cases reject clearly. Tests use production URL normalizer with no DOM/browser/backend/dependency installation.
