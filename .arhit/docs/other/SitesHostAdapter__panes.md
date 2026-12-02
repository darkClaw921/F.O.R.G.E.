# SitesHostAdapter::panes

Lists independently verified native agent panes belonging to the requested tmux session. Optional server must be absent/local because foreign-server requests are routed by Sites proxy middleware before this method runs. A pane needs one identifiable controlling agent and known OS process start times. Multiple valid panes remain separate choices for the frontend; zero candidates is an explicit unavailable state and never a shell fallback.
