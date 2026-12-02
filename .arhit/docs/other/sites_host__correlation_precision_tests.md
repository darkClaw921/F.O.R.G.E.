# sites_host::correlation_precision_tests

Three regression fixtures reproduce second-precision native journal starts and fast task start before host receipt. They verify send1793277158224 accepts newly observed native task1793277158000 in the same UTC second, rejects same-second baseline IDs and unseen tasks before the allowed second, rejects wrong PID/reused PID-start/other pane, accepts a later new epoch, and never reports completion for unknown, unfinished, missing or unobserved tasks. Tests use typed isolated task DTOs, no real agent input.
