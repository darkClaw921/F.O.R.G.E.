# agents::codex_terminal::tests::observed_truncated_basename_requires_a_long_matching_prefix

Regression coverage for native QA title shortening: complete basename and observed 21-character matching prefix plus ASCII ... yield the exact thread name, including names containing the separator. Foreign 21-character prefix, empty prefix, 20-character boundary, Unicode ellipsis, unshortened basename with appended ellipsis, empty name and control characters are rejected. This verifies conservative parsing independently of database matching.
