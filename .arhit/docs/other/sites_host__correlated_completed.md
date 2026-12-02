# sites_host::correlated_completed

Pure completion predicate for an already observed Sites task. Requires an observed ID, current matching task, the same pinned session/pane/PID/start binding, completed=true, nonempty ended_at_ms and Ended state. Absent tasks, unknown/working state, unavailable completion or changed identity all return false. This keeps preview reload tied to the submitted work rather than a generic agent idle transition.
