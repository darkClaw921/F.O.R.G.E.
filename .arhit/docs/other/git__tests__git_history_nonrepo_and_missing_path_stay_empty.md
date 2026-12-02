# git::tests::git_history_nonrepo_and_missing_path_stay_empty

Async isolated graceful-fallback regression: list_commits returns empty and commit_detail None for valid nonrepo tempfile and nonexistent descendant. No server/app launch, environment override or repository writes outside tempfile. Confirms fixing Git root discovery does not turn optional history into exposed process errors.
