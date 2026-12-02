# tmux-web/static/js/tabs/tabs.js

Tab dispatcher includes optional Sites pane and button. Entering Sites lazily imports the editor and shows its controller; leaving hides it so the controller suspends streaming. Existing terminal and other plugins retain their lifecycle. Root shell visibility is controlled by #sites-view.hidden.
