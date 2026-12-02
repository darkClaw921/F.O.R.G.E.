# native_push::SigningScope

One Apple signing scope belongs to exactly one environment and shared team/topic configuration. It owns keyId, parsed P256 signer,50-minute JWT cache and a freshly created HTTP2 HTTPS connection pool. Distinct sandbox/production slots never borrow each other; same-key cross-environment use requires explicit legacyBothEnvironments compatibility. Reload creates fresh connection pools even for unchanged keys while reusing only the valid same-identity JWT cache to respect Apple token update rate. No key/path/token appears in public status.
