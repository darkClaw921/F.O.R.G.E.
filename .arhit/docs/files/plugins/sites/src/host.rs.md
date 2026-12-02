# plugins/sites/src/host.rs

Explicit host boundary for exact tmux pane identity. PaneOrigin includes session, pane_id, pane_pid, display label, optional remote server, and opaque host fingerprint. SitesHost::panes resolves candidates, deliver validates identity and returns sent/reason/correlated task_id, completed reports only the submitted task. Unknown/busy/unsafe delivery remains pending; no pane fallback is implemented by the browser plugin. Host must preserve user input and perform a single multiline submission.
