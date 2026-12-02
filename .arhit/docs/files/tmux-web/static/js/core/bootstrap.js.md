# tmux-web/static/js/core/bootstrap.js

Wires the Sites navigation button and initial plugin availability probe. After configured remote-server discovery, repeats capability discovery so a plugin enabled only upstream remains visible. Actual browser/editor initialization remains lazy through the tab dispatcher. Existing bootstrap plugins and auth setup are preserved.
