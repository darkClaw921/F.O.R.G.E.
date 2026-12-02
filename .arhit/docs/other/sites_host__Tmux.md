# sites_host::Tmux

Bounded subprocess adapter for the existing tmux server. Production uses the default server; tests provide a private -S socket and empty config. Commands have a three-second timeout and kill-on-drop. Terminal capture verifies metadata before and after capture. Message buffers are loaded through stdin (never shell interpolation or argv message text) and pasted to an exact %pane_id with LF preservation. A private raw-tty Python fixture verifies UTF-8 multiline content and exactly one submit while a different pane is active.
