# tmux-web/Cargo.toml::dependencies.p256

Existing RustCrypto p2560.13 ecdsa/ecdh dependency adds pem for local Apple PKCS8 P8 signing keys. APNs ES256 reuses raw P1363 signing and existing base64/sha2 without another crypto backend or OpenSSL. Existing Web Push ECDH/VAPID behavior remains unchanged.
