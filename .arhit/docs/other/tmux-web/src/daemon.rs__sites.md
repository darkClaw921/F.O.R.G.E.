# tmux-web/src/daemon.rs::sites

Background daemon argument construction propagates RunOptions.sites as --sites. The existing explicit all-flags fixture now includes the new field and expects its argument, protecting devforge start --sites from silently starting a server without plugin routes.
