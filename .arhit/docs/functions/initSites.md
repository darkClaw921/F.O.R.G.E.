# initSites

Lazily mounts the singleton Sites view in #sites-view and wraps destroy to reset the singleton. Injects getContext from pure core state only: parseGlobalId(state.currentSession) supplies session and origin, with exact state.attachWsOrigin taking priority, matching terminal hyperlink behavior. This context is used only for opening an address in an empty workbench; existing previews remain pinned to their own origin/pane. No view module is imported and no socket/browser launch occurs merely on module import.
