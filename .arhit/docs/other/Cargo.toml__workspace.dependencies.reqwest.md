# Cargo.toml::workspace.dependencies.reqwest

Workspace reqwest0.12 retains default-features=false/json/stream/rustls-tls and adds http2 for APNs required HTTP2 transport. All workspace consumers still share one reqwest/rustls stack; native HTTP2-only Client does not change existing Web Push/proxy client configuration. No OpenSSL is introduced.
