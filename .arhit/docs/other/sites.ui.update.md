# sites.ui.update

Remembers an authoritative preview, feeds its exact preview/batch history to the motion state, renders tabs and refreshes active inspector. Motion observe ignores unrelated old batch completions and errors when record identity does not match. Selected inspection coordinates do not replace the immutable geometry of an already submitted batch. pending_reload remains owned by existing backend draft protection, with no motion action that clears or bypasses it.

On a new completed batch for active preview, compare incoming history with previous immutable stored history and clear only presenter pending/in-flight queue before motion.update. This prevents JPEGs received before completion but decoded late from satisfying the fresh-result fence; lastgood displayed node remains intact. Then remember state, feed motion controller, rerender tabs and current preview. Existing source ID/pane pin and pending_reload guard remain authoritative.
