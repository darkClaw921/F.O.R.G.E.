# plugins/sites/src/models.rs

Public Preview, Batch and OpenPreview DTOs. Preview carries current URL/title, fixed origin, selection, temporary changes, persisted batch history, deferred reload and visibility. Batch preserves comment, selected element, before/after changes, pending/sent/completed status and private screenshot path. validate_url restricts HTTP(S), rejects credentials, controls and overlong URLs; file/chrome/javascript/data navigation cannot be requested through the typed API.
