# native_push::drain_account

Generic broadcast backlog drain consumes both messages and repeated TryRecvError::Lagged markers until Empty/Closed, retaining only ordered LoginState identity transitions. Called after account snapshots and lag resync so incomplete old messages are discarded rather than mislabeled under a later account. Pure broadcast fixture covers overflow, new-account transition, empty remainder and logout. Source tmux-web/src/native_push/events.rs.
