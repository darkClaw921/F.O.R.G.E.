# native_push::EnvironmentStatus

Additive status.environments sandbox/production entries each expose configured, p8Present and sanitized lastError, never key identifiers/paths/material. Top configured/p8Present means any environment; clients must check the device build environment entry. Absent environment cannot enqueue or send APNs through a different slot. Native entitlements development maps sandbox; production maps production.
