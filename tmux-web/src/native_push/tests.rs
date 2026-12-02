use super::*;
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
};
use base64::Engine;
use p256::{
    ecdsa::{signature::Verifier, Signature, SigningKey},
    pkcs8::{EncodePrivateKey, LineEnding},
};
use std::collections::VecDeque;
use tower::ServiceExt;

#[derive(Default)]
struct FixtureTransport {
    requests: Mutex<Vec<transport::Request>>,
    replies: Mutex<VecDeque<Result<transport::Reply, ()>>>,
}
#[async_trait::async_trait]
impl transport::Transport for FixtureTransport {
    async fn send(&self, request: transport::Request) -> Result<transport::Reply, ()> {
        self.requests.lock().unwrap().push(request);
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Ok(transport::Reply {
                status: 200,
                ..Default::default()
            }))
    }
}
struct Fixture {
    dir: tempfile::TempDir,
    state: Arc<NativePush>,
    transport: Arc<FixtureTransport>,
    signer: SigningKey,
}
impl Fixture {
    fn new(enabled: bool, paired: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let signer = SigningKey::random(&mut rand_core::OsRng);
        let key = dir.path().join("fixture.p8");
        forge_atomic::write_bytes_atomic(
            &key,
            signer.to_pkcs8_pem(LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        let config = Config {
            enabled,
            team_id: "TEAM000001".into(),
            key_id: "KEY0000001".into(),
            topic: "tech.forge.fixture".into(),
            key_path: key.to_string_lossy().into(),
            legacy_both_environments: true,
            ..Default::default()
        };
        let config_path = dir.path().join("native_push.json");
        forge_atomic::write_bytes_atomic(&config_path, &serde_json::to_vec(&config).unwrap())
            .unwrap();
        let transport = Arc::new(FixtureTransport::default());
        let state = NativePush::open(
            config_path,
            dir.path().join("state.json"),
            paired.then(|| "paired-fixture".into()),
            transport.clone(),
        )
        .unwrap();
        Self {
            dir,
            state,
            transport,
            signer,
        }
    }
    fn device(&self) -> RegisterDevice {
        RegisterDevice {
            host_id: self.state.status().host_id,
            installation_id: uuid::Uuid::new_v4().to_string(),
            registration_secret: base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([19; 32]),
            token: "ab".repeat(32),
            topic: "tech.forge.fixture".into(),
            environment: Environment::Sandbox,
            platform: "ios".into(),
            locale: "ru".into(),
            sources: [Source::Messenger, Source::Complete, Source::Attention].into(),
        }
    }
    fn register(&self) -> Registration {
        let device = self.device();
        self.state
            .store
            .lock()
            .unwrap()
            .register(device, "tech.forge.fixture")
            .unwrap()
    }
}
#[tokio::test]
async fn mandatory_pairing_and_device_secret_cannot_be_bypassed() {
    let fixture = Fixture::new(false, true);
    let app = router(fixture.state.clone());
    for token in [None, Some("Bearer wrong")] {
        let mut request = Request::builder().uri("/api/native/push/status");
        if let Some(token) = token {
            request = request.header("authorization", token);
        };
        assert_eq!(
            app.clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let legacy = Fixture::new(false, false);
    assert_eq!(
        router(legacy.state)
            .oneshot(
                Request::builder()
                    .uri("/api/native/push/status")
                    .header("authorization", "Bearer paired-fixture")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let mut device = fixture.device();
    let original = device.clone();
    let registered = fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(device.clone(), "tech.forge.fixture")
        .unwrap();
    let again = fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(device.clone(), "tech.forge.fixture")
        .unwrap();
    assert_eq!(registered.device_id, again.device_id);
    device.registration_secret = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([21; 32]);
    assert!(fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(device, "tech.forge.fixture")
        .is_err());
    assert!(fixture
        .state
        .store
        .lock()
        .unwrap()
        .remove(
            &registered.device_id,
            RemoveDevice {
                host_id: uuid::Uuid::new_v4().to_string(),
                registration_secret: original.registration_secret.clone()
            }
        )
        .is_err());
    assert!(fixture
        .state
        .store
        .lock()
        .unwrap()
        .remove(
            &registered.device_id,
            RemoveDevice {
                host_id: original.host_id,
                registration_secret: original.registration_secret
            }
        )
        .is_ok());
}
#[tokio::test]
async fn status_redacts_private_material_and_files_are_owner_only() {
    let fixture = Fixture::new(true, true);
    let registered = fixture.register();
    let response = router(fixture.state.clone())
        .oneshot(
            Request::builder()
                .uri("/api/native/push/status")
                .header("authorization", "Bearer paired-fixture")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(
        !text.contains("PRIVATE KEY")
            && !text.contains("keyPath")
            && !text.contains(&"ab".repeat(32))
            && !text.contains(&registered.device_id)
    );
    assert!(!text.contains("TEAM000001") && !text.contains("KEY0000001"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for file in ["fixture.p8", "native_push.json", "state.json"] {
            assert_eq!(
                std::fs::metadata(fixture.dir.path().join(file))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }
    let path = fixture.dir.path().join("native_push.json");
    std::fs::write(&path, b"{bad private configuration}").unwrap();
    let status = fixture.state.reload();
    assert!(!status.configured);
    assert!(!serde_json::to_string(&status)
        .unwrap()
        .contains(fixture.dir.path().to_str().unwrap()));
}
#[tokio::test]
async fn http2_headers_es256_signature_and_payload_match_apns_contract() {
    let fixture = Fixture::new(true, true);
    fixture.register();
    let mut event = Notification::new(Source::Messenger, "telegram:account:chat:message");
    event.provider = Some("telegram".into());
    event.account_id = Some("account".into());
    event.chat_id = Some("chat".into());
    event.message_id = Some("message".into());
    fixture.state.emit(event).await.unwrap();
    fixture
        .state
        .deliver_next(chrono::Utc::now().timestamp())
        .await;
    let mut requests = fixture.transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let request = requests.remove(0);
    assert!(request
        .url
        .starts_with("https://api.sandbox.push.apple.com/3/device/"));
    assert_eq!(request.topic, "tech.forge.fixture");
    assert_eq!(request.collapse_id.len(), 64);
    assert!(request.payload.len() <= 4096);
    let payload: serde_json::Value = serde_json::from_slice(&request.payload).unwrap();
    assert_eq!(payload["forge"]["hostId"], fixture.state.status().host_id);
    assert_eq!(payload["forge"]["chatId"], "chat");
    assert!(payload["forge"]["createdAt"].as_i64().unwrap() > 0);
    assert_eq!(payload["aps"]["alert"]["body"], "Получено новое сообщение");
    assert!(payload["forge"].get("body").is_none());
    let jwt = request.authorization.strip_prefix("bearer ").unwrap();
    let parts: Vec<_> = jwt.split('.').collect();
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header: serde_json::Value = serde_json::from_slice(&b64.decode(parts[0]).unwrap()).unwrap();
    assert_eq!(header["alg"], "ES256");
    assert_eq!(header["kid"], "KEY0000001");
    let claims: serde_json::Value = serde_json::from_slice(&b64.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(claims["iss"], "TEAM000001");
    fixture
        .signer
        .verifying_key()
        .verify(
            format!("{}.{}", parts[0], parts[1]).as_bytes(),
            &Signature::from_slice(&b64.decode(parts[2]).unwrap()).unwrap(),
        )
        .unwrap();
    let actual = transport::Http2Transport::new()
        .unwrap()
        .request(request)
        .build()
        .unwrap();
    assert_eq!(actual.version(), reqwest::Version::HTTP_2);
    assert_eq!(actual.headers()["apns-push-type"], "alert");
    assert_eq!(actual.headers()["apns-priority"], "10");
    assert_eq!(actual.headers()["apns-topic"], "tech.forge.fixture");
    assert!(!actual.headers().contains_key("cookie"));
}
#[tokio::test]
async fn disabled_optout_foreign_host_and_persistent_dedup_prevent_delivery() {
    let fixture = Fixture::new(false, true);
    fixture.register();
    fixture
        .state
        .emit(Notification::new(Source::Attention, "one"))
        .await
        .unwrap();
    fixture
        .state
        .deliver_next(chrono::Utc::now().timestamp())
        .await;
    assert!(fixture.transport.requests.lock().unwrap().is_empty());
    let fixture = Fixture::new(true, true);
    let mut device = fixture.device();
    device.sources.clear();
    fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(device, "tech.forge.fixture")
        .unwrap();
    fixture
        .state
        .emit(Notification::new(Source::Attention, "one"))
        .await
        .unwrap();
    assert!(fixture.state.store.lock().unwrap().data.jobs.is_empty());
    let fixture = Fixture::new(true, true);
    fixture.register();
    let mut event = Notification::new(Source::Complete, "stable-event");
    event.session_id = Some("$42".into());
    fixture.state.emit(event.clone()).await.unwrap();
    fixture.state.emit(event.clone()).await.unwrap();
    assert_eq!(fixture.state.store.lock().unwrap().data.jobs.len(), 1);
    let restored = NativePush::open(
        fixture.dir.path().join("native_push.json"),
        fixture.dir.path().join("state.json"),
        Some("paired-fixture".into()),
        fixture.transport.clone(),
    )
    .unwrap();
    restored.emit(event).await.unwrap();
    assert_eq!(restored.store.lock().unwrap().data.jobs.len(), 1);
    let mut foreign = Notification::new(Source::Complete, "foreign");
    foreign.origin = "other-host".into();
    assert!(restored.emit(foreign).await.is_err());
}
#[tokio::test]
async fn transient_retries_are_bounded_and_invalid_tokens_are_pruned() {
    let fixture = Fixture::new(true, true);
    fixture.register();
    let now = chrono::Utc::now().timestamp();
    fixture.transport.replies.lock().unwrap().extend([
        Ok(transport::Reply {
            status: 429,
            retry_after: Some(1),
            ..Default::default()
        }),
        Ok(transport::Reply {
            status: 503,
            ..Default::default()
        }),
        Ok(transport::Reply {
            status: 503,
            ..Default::default()
        }),
    ]);
    fixture
        .state
        .emit(Notification::new(Source::Attention, "retry"))
        .await
        .unwrap();
    fixture.state.deliver_next(now).await;
    let first = fixture.state.store.lock().unwrap().data.jobs[0].next_at;
    assert!(first >= now + 60);
    fixture.state.deliver_next(first).await;
    let second = fixture.state.store.lock().unwrap().data.jobs[0].next_at;
    assert!(second >= first + 900);
    fixture.state.deliver_next(second).await;
    assert!(fixture.state.store.lock().unwrap().data.jobs.is_empty());
    assert_eq!(fixture.transport.requests.lock().unwrap().len(), 3);
    {
        let requests = fixture.transport.requests.lock().unwrap();
        assert!(requests.iter().all(|r| r.apns_id == requests[0].apns_id
            && r.collapse_id == requests[0].collapse_id
            && r.payload == requests[0].payload
            && r.expiration == requests[0].expiration));
    }
    let fixture = Fixture::new(true, true);
    fixture.register();
    fixture
        .transport
        .replies
        .lock()
        .unwrap()
        .push_back(Ok(transport::Reply {
            status: 400,
            reason: "BadDeviceToken".into(),
            ..Default::default()
        }));
    fixture
        .state
        .emit(Notification::new(Source::Attention, "invalid"))
        .await
        .unwrap();
    fixture.state.deliver_next(now).await;
    assert_eq!(fixture.state.status().device_count, 0);
}
#[tokio::test]
async fn jwt_cache_and_uncertain_network_failures_do_not_leak_or_replay() {
    let fixture = Fixture::new(true, true);
    fixture.register();
    let now = chrono::Utc::now().timestamp();
    let provider = fixture.state.provider.read().unwrap().clone();
    let original = provider
        .scope(Environment::Sandbox)
        .unwrap()
        .token(now)
        .await
        .unwrap();
    assert_eq!(
        original,
        provider
            .scope(Environment::Sandbox)
            .unwrap()
            .token(now + 1200)
            .await
            .unwrap()
    );
    fixture.state.reload();
    let reloaded = fixture.state.provider.read().unwrap().clone();
    assert_eq!(
        original,
        reloaded
            .scope(Environment::Sandbox)
            .unwrap()
            .token(now + 1201)
            .await
            .unwrap()
    );
    assert_ne!(
        original,
        reloaded
            .scope(Environment::Sandbox)
            .unwrap()
            .token(now + 3001)
            .await
            .unwrap()
    );
    let fixture = Fixture::new(true, true);
    fixture.register();
    fixture.transport.replies.lock().unwrap().push_back(Err(()));
    fixture
        .state
        .emit(Notification::new(Source::Attention, "network"))
        .await
        .unwrap();
    fixture.state.deliver_next(now).await;
    fixture.state.deliver_next(now + 9999).await;
    assert_eq!(fixture.transport.requests.lock().unwrap().len(), 1);
    let status = serde_json::to_string(&fixture.state.status()).unwrap();
    assert!(
        !status.contains(&"ab".repeat(32))
            && !status.contains("/3/device/")
            && !status.contains("Bearer")
    );
}

#[tokio::test]
async fn device_routes_are_idempotent_secret_bound_and_do_not_echo_secrets() {
    let fixture = Fixture::new(false, true);
    let body = fixture.device();
    let app = router(fixture.state.clone());
    let register = || {
        Request::builder()
            .method("POST")
            .uri("/api/native/push/devices")
            .header("authorization", "Bearer paired-fixture")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&body).unwrap()))
            .unwrap()
    };
    let response = app.clone().oneshot(register()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let data = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
    let value: serde_json::Value = serde_json::from_slice(&data).unwrap();
    let id = value["deviceId"].as_str().unwrap();
    assert_eq!(value["hostId"], body.host_id);
    assert!(!String::from_utf8_lossy(&data).contains(&body.registration_secret));
    assert!(!String::from_utf8_lossy(&data).contains(&body.token));
    assert_eq!(
        app.clone().oneshot(register()).await.unwrap().status(),
        StatusCode::OK
    );
    let bad = serde_json::json!({"hostId":body.host_id,"registrationSecret":"wrong-secret"});
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/native/push/devices/{id}"))
                .header("authorization", "Bearer paired-fixture")
                .header("content-type", "application/json")
                .body(Body::from(bad.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(fixture.state.status().device_count, 1);
    let good =
        serde_json::json!({"hostId":body.host_id,"registrationSecret":body.registration_secret});
    assert_eq!(
        app.oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/native/push/devices/{id}"))
                .header("authorization", "Bearer paired-fixture")
                .header("content-type", "application/json")
                .body(Body::from(good.to_string()))
                .unwrap()
        )
        .await
        .unwrap()
        .status(),
        StatusCode::NO_CONTENT
    );
}
#[tokio::test]
async fn unconfigured_host_emits_only_resident_events_and_payload_limit_is_utf8_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let transport = Arc::new(FixtureTransport::default());
    let state = NativePush::open(
        dir.path().join("absent.json"),
        dir.path().join("state.json"),
        Some("paired".into()),
        transport.clone(),
    )
    .unwrap();
    assert!(!state.status().configured && !state.status().enabled);
    let mut resident = state.events.subscribe();
    let event = Notification::new(Source::Complete, "resident-only");
    state.emit(event.clone()).await.unwrap();
    assert_eq!(resident.recv().await.unwrap().event_id, event.event_id);
    state.emit(event).await.unwrap();
    assert!(resident.try_recv().is_err());
    state.deliver_next(chrono::Utc::now().timestamp()).await;
    assert!(transport.requests.lock().unwrap().is_empty());
    let mut oversized = Notification::new(Source::Messenger, "oversized");
    oversized.chat_id = Some("я".repeat(2500));
    assert!(oversized.payload().is_err());
    assert!(state.emit(oversized).await.is_err());
    assert!(resident.try_recv().is_err());
}
#[test]
fn stale_apns_invalidation_never_deletes_a_newer_registration() {
    assert_eq!(transport::retry_after("120", 0), Some(120));
    assert_eq!(
        transport::retry_after("Thu, 01 Jan 1970 00:02:00 GMT", 0),
        Some(120)
    );
    let reply = transport::Reply {
        status: 410,
        reason: "Unregistered".into(),
        timestamp: Some(1000),
        ..Default::default()
    };
    assert!(!transport::permanent_token_error(&reply, 2));
    assert!(transport::permanent_token_error(&reply, 1));
    for status in [400, 401, 403, 413] {
        assert_eq!(
            transport::retry_delay(
                &transport::Reply {
                    status,
                    ..Default::default()
                },
                1
            ),
            None
        );
    }
}

#[test]
fn lagged_account_backlog_is_drained_without_relabeling_old_messages() {
    #[derive(Clone, Debug)]
    enum Event {
        Login(Option<String>),
        Message,
    }
    let (tx, mut rx) = tokio::sync::broadcast::channel(2);
    for _ in 0..8 {
        tx.send(Event::Message).unwrap();
    }
    tx.send(Event::Login(Some("new-account".into()))).unwrap();
    tx.send(Event::Message).unwrap();
    let mut account = Some("old-account".into());
    events::drain_account(&mut rx, &mut account, |event| match event {
        Event::Login(value) => Some(value),
        Event::Message => None,
    });
    assert_eq!(account.as_deref(), Some("new-account"));
    assert!(rx.try_recv().is_err());
    tx.send(Event::Login(None)).unwrap();
    events::drain_account(&mut rx, &mut account, |event| match event {
        Event::Login(value) => Some(value),
        Event::Message => None,
    });
    assert!(account.is_none());
}

#[tokio::test]
async fn environment_scoped_keys_use_distinct_signers_and_reload_connection_pools() {
    let fixture = Fixture::new(true, true);
    let production = SigningKey::random(&mut rand_core::OsRng);
    let production_path = fixture.dir.path().join("production.p8");
    forge_atomic::write_bytes_atomic(
        &production_path,
        production.to_pkcs8_pem(LineEnding::LF).unwrap().as_bytes(),
    )
    .unwrap();
    let config = Config {
        enabled: true,
        team_id: "TEAM000001".into(),
        topic: "tech.forge.fixture".into(),
        sandbox: Some(Credential {
            key_id: "SANDBOX001".into(),
            key_path: fixture
                .dir
                .path()
                .join("fixture.p8")
                .to_string_lossy()
                .into(),
        }),
        production: Some(Credential {
            key_id: "PRODUCT001".into(),
            key_path: production_path.to_string_lossy().into(),
        }),
        ..Default::default()
    };
    forge_atomic::write_bytes_atomic(
        &fixture.state.config_path,
        &serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let status = fixture.state.reload();
    assert!(
        status.environments[&Environment::Sandbox].configured
            && status.environments[&Environment::Production].configured
    );
    let provider = fixture.state.provider.read().unwrap().clone();
    let sandbox_pool = provider.scope(Environment::Sandbox).unwrap().connection.id;
    let production_pool = provider
        .scope(Environment::Production)
        .unwrap()
        .connection
        .id;
    assert_ne!(sandbox_pool, production_pool);
    let sandbox = fixture.device();
    let mut prod = fixture.device();
    prod.environment = Environment::Production;
    fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(sandbox, "tech.forge.fixture")
        .unwrap();
    fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(prod, "tech.forge.fixture")
        .unwrap();
    fixture
        .state
        .emit(Notification::new(Source::Attention, "both-scopes"))
        .await
        .unwrap();
    let now = chrono::Utc::now().timestamp();
    fixture.state.deliver_next(now).await;
    fixture.state.deliver_next(now).await;
    let requests = fixture.transport.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests.iter() {
        let sandbox = request.url.contains("api.sandbox.push.apple.com");
        let pieces: Vec<_> = request
            .authorization
            .strip_prefix("bearer ")
            .unwrap()
            .split('.')
            .collect();
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header: serde_json::Value =
            serde_json::from_slice(&b64.decode(pieces[0]).unwrap()).unwrap();
        assert_eq!(
            header["kid"],
            if sandbox { "SANDBOX001" } else { "PRODUCT001" }
        );
        let signer = if sandbox {
            &fixture.signer
        } else {
            &production
        };
        signer
            .verifying_key()
            .verify(
                format!("{}.{}", pieces[0], pieces[1]).as_bytes(),
                &Signature::from_slice(&b64.decode(pieces[2]).unwrap()).unwrap(),
            )
            .unwrap();
        assert_eq!(
            request.connection.id,
            if sandbox {
                sandbox_pool
            } else {
                production_pool
            }
        );
    }
    drop(requests);
    fixture.state.reload();
    let reloaded = fixture.state.provider.read().unwrap().clone();
    assert_ne!(
        sandbox_pool,
        reloaded.scope(Environment::Sandbox).unwrap().connection.id
    );
    assert_ne!(
        production_pool,
        reloaded
            .scope(Environment::Production)
            .unwrap()
            .connection
            .id
    );
}
#[tokio::test]
async fn missing_environment_cannot_borrow_another_key_and_legacy_requires_explicit_optin() {
    let fixture = Fixture::new(true, true);
    let mut config = fixture.state.provider.read().unwrap().config.clone();
    config.legacy_both_environments = false;
    forge_atomic::write_bytes_atomic(
        &fixture.state.config_path,
        &serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    assert!(!fixture.state.reload().configured);
    config.sandbox = Some(Credential {
        key_id: config.key_id.clone(),
        key_path: config.key_path.clone(),
    });
    config.key_id.clear();
    config.key_path.clear();
    forge_atomic::write_bytes_atomic(
        &fixture.state.config_path,
        &serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let status = fixture.state.reload();
    assert!(status.environments[&Environment::Sandbox].configured);
    assert!(!status.environments[&Environment::Production].configured);
    assert!(!status.environments[&Environment::Production].p8_present);
    let mut device = fixture.device();
    device.environment = Environment::Production;
    fixture
        .state
        .store
        .lock()
        .unwrap()
        .register(device, "tech.forge.fixture")
        .unwrap();
    fixture
        .state
        .emit(Notification::new(Source::Attention, "no-production-key"))
        .await
        .unwrap();
    fixture
        .state
        .deliver_next(chrono::Utc::now().timestamp())
        .await;
    assert!(fixture.transport.requests.lock().unwrap().is_empty());
    assert!(fixture.state.store.lock().unwrap().data.jobs.is_empty());
    config.production = config.sandbox.clone();
    forge_atomic::write_bytes_atomic(
        &fixture.state.config_path,
        &serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    assert!(!fixture.state.reload().environments[&Environment::Production].configured);
}

#[tokio::test]
async fn expired_alerts_are_retired_before_reenabled_delivery() {
    let fixture = Fixture::new(true, true);
    fixture.register();
    let now = chrono::Utc::now().timestamp();
    fixture
        .state
        .emit(Notification::new(
            Source::Attention,
            "expired-after-disable",
        ))
        .await
        .unwrap();
    fixture.state.store.lock().unwrap().data.jobs[0]
        .event
        .created_at = now - NOTIFICATION_TTL_SECS;
    fixture.state.deliver_next(now).await;
    assert!(fixture.transport.requests.lock().unwrap().is_empty());
    assert!(fixture.state.store.lock().unwrap().data.jobs.is_empty());
}
