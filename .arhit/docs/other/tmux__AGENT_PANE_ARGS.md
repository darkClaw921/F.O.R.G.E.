# tmux::AGENT_PANE_ARGS

Shared five-argument production command for agent pane inventory: -u list-panes -a -F AGENT_PANE_FORMAT. Explicit UTF8 prevents tmux from replacing the U+001F machine field delimiter in GUI environments without LANG/LC_CTYPE. list_agent_panes uses these arguments with its normal timeout; the private-server regression reuses them so removing -u breaks the actual output contract rather than only a string assertion. No dependencies or user configuration changes.
