# tmux-web/tests/sites_frontend_suite.rs

Standard Cargo integration gate discovers every sites_*.test.mjs frontend behavior suite and executes it with Node. Fails on missing suites, missing Node, nonzero exit or assertion failures, preserving stdout/stderr diagnostics. Includes model/API tests, origin-pinned terminal-link tests and real Chrome UI fixtures. Browser fixtures use private profiles and fake APIs; production browser tests separately live in forge-sites. This gate is automatically included by cargo test -p devforge and the workspace pre-commit hook.
