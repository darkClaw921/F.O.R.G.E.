# idle_close_allowed

Sites idle lifecycle policy, pure predicate tested exhaustively over visibility/subscriber/dirty flags: hidden AND zero subscribers AND no visual changes AND no comment draft permits idle close. The caller holds the operation mutex through checking and closing so an arriving editor action cannot race the cleanup. Dirty previews remain paused and count toward the configured eight-preview limit until explicitly closed or submitted/reset.
