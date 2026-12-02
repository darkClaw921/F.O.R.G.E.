//! Загрузка/сохранение `~/.config/forge/server_config.json` и резолвинг
//! эффективной конфигурации сервера для Phase 1 (remote-mode).
//!
//! ## Формат файла
//!
//! ```json
//! {
//!   "auth_token": "<64-hex>",
//!   "bind": "0.0.0.0",
//!   "port": 7331
//! }
//! ```
//!
//! Все три поля опциональны. Если файла нет — `load_from()` возвращает
//! `Ok(None)` (нет ошибки). Это позволяет первой запустить `devforge run`
//! без какого-либо конфига.
//!
//! ## Приоритет источников
//!
//! Финальные эффективные значения для bind/port/auth_token собираются по
//! правилу: **CLI > server_config.json > env > default**. См.
//! [`resolve`].
//!
//! ## Auto remote-mode
//!
//! Если в server_config.json присутствует `auth_token` ИЛИ `bind`, то
//! `remote_mode` подразумевается автоматически — даже без `--remote` в CLI.
//! Это позволяет пользователю один раз настроить через
//! `devforge pair --generate` (Phase 2) и потом просто запускать
//! `devforge start` без флагов.
//!
//! ## Atomic save
//!
//! `save_to()` пишет во временный файл `*.tmp` рядом с целью, fsync'ит и
//! делает `rename()` поверх (atomic в пределах одного mount-point на
//! POSIX). Паттерн полностью совпадает с `projects.rs::ProjectStore::save`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::cli::{self, RunOptions, DEFAULT_PORT};
#[cfg(test)]
use crate::cli::ENV_AUTH_TOKEN;

/// Содержимое `~/.config/forge/server_config.json`. Все поля опциональны.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Opt-in PWA-режим из файла. `Some(true)` ⇒ включает PWA даже без
    /// CLI-флага `--pwa` (file-источник в цепочке приоритетов CLI > file >
    /// env > default). `None`/`Some(false)` ⇒ файл не настаивает на PWA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pwa: Option<bool>,
    /// Opt-in плагин Telegram из файла. `Some(true)` ⇒ включает плагин
    /// даже без CLI-флага `--telegram` (file-источник в цепочке CLI >
    /// file > env > default). `None`/`Some(false)` ⇒ файл не настаивает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telegram: Option<bool>,
    /// Opt-in плагин VK из файла. `Some(true)` ⇒ включает плагин даже без
    /// CLI-флага `--vk` (file-источник в цепочке CLI > file > env >
    /// default). `None`/`Some(false)` ⇒ файл не настаивает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vk: Option<bool>,
    /// Opt-in плагин Bitrix24 из файла. `Some(true)` ⇒ включает плагин даже
    /// без CLI-флага `--bitrix` (file-источник в цепочке CLI > file > env >
    /// default). `None`/`Some(false)` ⇒ файл не настаивает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrix: Option<bool>,
    /// Opt-in плагин встреч из файла. `Some(true)` ⇒ включает плагин даже без
    /// CLI-флага `--meet` (file-источник в цепочке CLI > file > env >
    /// default). `None`/`Some(false)` ⇒ файл не настаивает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meet: Option<bool>,
    /// Opt-in плагин личного трекера из файла. `Some(true)` ⇒ включает плагин
    /// даже без CLI-флага `--tracker` (file-источник в цепочке CLI > file >
    /// env > default). `None`/`Some(false)` ⇒ файл не настаивает.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sites: Option<bool>,
}


/// Эффективная конфигурация сервера после применения приоритетов
/// CLI > file > env > default. Возвращается из [`resolve`].
#[derive(Debug, Clone)]
pub struct EffectiveConfig {
    /// Финальный bind-адрес. При `remote_mode=false` тут всегда `127.0.0.1`
    /// (см. контракт [`resolve`]). При `remote_mode=true` — то, что указал
    /// пользователь (CLI/файл) или default `0.0.0.0`.
    pub bind: String,
    pub port: u16,
    /// Bearer-token. `Some` если remote-mode активен и токен есть/был
    /// сгенерирован. `None` при legacy localhost.
    pub auth_token: Option<String>,
    /// True ⇒ публичный режим (auth+bind expansion). False ⇒ legacy
    /// localhost (текущее поведение до Phase 1).
    pub remote_mode: bool,
    /// Opt-in PWA-режим (см. [`resolve`]). True ⇒ активирован через
    /// `--pwa` / `server_config.json` / env `DEVFORGE_PWA`. False (default)
    /// ⇒ поведение байт-в-байт как раньше: ни роутов `/api/pwa/*`, ни файла
    /// `~/.forge/vapid.json`. Источник истины для гейтинга всех backend-фич
    /// PWA в `main.rs`.
    pub pwa_enabled: bool,
    /// Opt-in плагин Telegram (см. [`resolve`]). True ⇒ активирован через
    /// `--telegram` / `server_config.json` / env `DEVFORGE_TELEGRAM`.
    /// False (default) ⇒ поведение байт-в-байт как раньше: роуты
    /// `/api/telegram/*` и `/ws/telegram` не регистрируются, кнопка ✈ во
    /// фронте остаётся скрытой (её гейт — 200 на `GET /api/telegram/status`).
    pub telegram_enabled: bool,
    /// Opt-in плагин VK (см. [`resolve`]). True ⇒ активирован через `--vk` /
    /// `server_config.json` / env `DEVFORGE_VK`. False (default) ⇒ поведение
    /// байт-в-байт как раньше: роуты `/api/vk/*` и `/ws/vk` не
    /// регистрируются, кнопка Ⓥ во фронте остаётся скрытой (её гейт — 200 на
    /// `GET /api/vk/status`).
    pub vk_enabled: bool,
    /// Opt-in плагин Bitrix24 (см. [`resolve`]). True ⇒ активирован через
    /// `--bitrix` / `server_config.json` / env `DEVFORGE_BITRIX`. False
    /// (default) ⇒ поведение байт-в-байт как раньше: роуты `/api/bitrix/*` и
    /// `/ws/bitrix` не регистрируются, кнопка вкладки во фронте остаётся
    /// скрытой (её гейт — 200 на `GET /api/bitrix/status`).
    pub bitrix_enabled: bool,
    /// Opt-in плагин встреч (см. [`resolve`]). True ⇒ активирован через
    /// `--meet` / `server_config.json` / env `DEVFORGE_MEET`. False (default)
    /// ⇒ поведение байт-в-байт как раньше: роуты `/api/meet/*` и `/ws/meet`
    /// не регистрируются, а `GET /api/meet/status` отдаёт 404 — это и есть
    /// контракт фронтового гейта: кнопка встречи в лентах не рисуется вовсе.
    pub meet_enabled: bool,
    /// Opt-in плагин личного таск/тайм-трекера (см. [`resolve`]). True ⇒
    /// активирован через `--tracker` / `server_config.json` / env
    /// `DEVFORGE_TRACKER`. False (default) ⇒ поведение байт-в-байт как раньше:
    /// роуты `/api/tracker/*` и `/ws/tracker` не регистрируются, а
    /// `GET /api/tracker/status` отдаёт 404 — это и есть контракт фронтового
    /// гейта: кнопка вкладки «Мои задачи» не рисуется вовсе.
    pub tracker_enabled: bool,
    pub sites_enabled: bool,
}

/// Имя env-переменной, включающей PWA-режим (низший приоритет после CLI и
/// файла). Принимает truthy-значения `1`/`true`/`yes`/`on` (case-insensitive).
pub const ENV_PWA: &str = "DEVFORGE_PWA";

/// Имя env-переменной, включающей плагин Telegram (низший приоритет после
/// CLI и файла). Принимает те же truthy-значения, что и [`ENV_PWA`].
pub const ENV_TELEGRAM: &str = "DEVFORGE_TELEGRAM";

/// Имя env-переменной, включающей плагин VK (низший приоритет после CLI и
/// файла). Принимает те же truthy-значения, что и [`ENV_PWA`].
pub const ENV_VK: &str = "DEVFORGE_VK";

/// Имя env-переменной, включающей плагин Bitrix24 (низший приоритет после
/// CLI и файла). Принимает те же truthy-значения, что и [`ENV_PWA`].
pub const ENV_BITRIX: &str = "DEVFORGE_BITRIX";

/// Имя env-переменной, включающей плагин встреч (низший приоритет после CLI
/// и файла). Принимает те же truthy-значения, что и [`ENV_PWA`].
pub const ENV_MEET: &str = "DEVFORGE_MEET";

/// Имя env-переменной, включающей плагин личного трекера (низший приоритет
/// после CLI и файла). Принимает те же truthy-значения, что и [`ENV_PWA`].
pub const ENV_SITES: &str = "DEVFORGE_SITES";
pub const ENV_TRACKER: &str = "DEVFORGE_TRACKER";

/// Парсинг truthy-значения env-флага: `1`/`true`/`yes`/`on` (любой регистр)
/// ⇒ `true`; всё остальное ⇒ `false`.
fn env_flag_is_truthy(val: &str) -> bool {
    let v = val.trim();
    v.eq_ignore_ascii_case("1")
        || v.eq_ignore_ascii_case("true")
        || v.eq_ignore_ascii_case("yes")
        || v.eq_ignore_ascii_case("on")
}

/// `~/.config/forge/server_config.json` (стиль `cli::pid_path`).
pub fn default_server_config_path() -> Result<PathBuf> {
    Ok(cli::state_dir()?.join("server_config.json"))
}

/// Загрузить файл по умолчанию. Удобный shortcut для [`load_from`].
pub fn load() -> Result<Option<ServerConfig>> {
    let path = default_server_config_path()?;
    load_from(&path)
}

/// Загрузить `ServerConfig` из произвольного пути.
///
/// - Файл отсутствует → `Ok(None)` (не ошибка).
/// - Файл существует, но не парсится → `Err` с контекстом.
pub fn load_from(path: &Path) -> Result<Option<ServerConfig>> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let cfg: ServerConfig = serde_json::from_str(&raw)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    Ok(Some(cfg))
}

/// Сохранить в файл по умолчанию (создавая `~/.config/forge/` при нужде).
#[allow(dead_code)]
pub fn save(cfg: &ServerConfig) -> Result<()> {
    let path = default_server_config_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    save_to(&path, cfg)
}

/// Atomic save: write tmp + rename. Тот же паттерн, что в
/// `projects.rs::ProjectStore::save` (lines 165-191).
pub fn save_to(path: &Path, cfg: &ServerConfig) -> Result<()> {
    let body = serde_json::to_vec_pretty(cfg).context("failed to serialize ServerConfig")?;

    let mut tmp = path.to_path_buf();
    let mut tmp_name = tmp.file_name().map(|s| s.to_owned()).unwrap_or_default();
    tmp_name.push(".tmp");
    tmp.set_file_name(tmp_name);

    std::fs::write(&tmp, &body)
        .with_context(|| format!("failed to write tmp {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| {
        format!("failed to rename {} -> {}", tmp.display(), path.display())
    })?;
    Ok(())
}

/// Резолвинг эффективной конфигурации сервера.
///
/// **Источники в порядке убывания приоритета:**
/// 1. CLI (`--port`, `--bind`, `--token`, `--remote`).
/// 2. `server_config.json` (`port`, `bind`, `auth_token`).
/// 3. Env `DEVFORGE_AUTH_TOKEN` — учитывается ВНУТРИ CLI-парсера
///    (см. `cli::parse_from`): если `--token` не задан, env подмешивается
///    в `RunOptions.token`. Поэтому здесь env уже виден как «CLI».
///    Этот шаг нужен только для случая, когда даже env пуст и есть только
///    содержимое файла — тогда файл выигрывает.
/// 4. Default: bind=127.0.0.1 (или 0.0.0.0 при remote_mode), port=7331,
///    auth_token=None.
///
/// **Remote-mode только при явном CLI-флаге** `--remote`. Раньше файл
/// `server_config.json` мог авто-включать remote-mode если в нём
/// сохранены `auth_token`/`bind` — это сбивало с толку: после одного
/// запуска с `--remote` следующий `cargo run` без флагов автоматически
/// поднимался на `0.0.0.0` и просил токен. Теперь это требует явного
/// `--remote`. Файл по-прежнему используется как кэш токена/порта/bind
/// (см. ниже), но сам факт его наличия НЕ переключает режим.
///
/// **Auto-generation токена** делается в отдельной фазе (см.
/// [`finalize_token`]) — `resolve` сам токен не генерирует, чтобы
/// resolver оставался pure-функцией.
///
/// Тонкая обёртка над [`resolve_with_env`]: переменные окружения читаются
/// ЗДЕСЬ и только здесь.
pub fn resolve(cli_opts: &RunOptions, file_cfg: Option<&ServerConfig>) -> EffectiveConfig {
    resolve_with_env(cli_opts, file_cfg, &|key| std::env::var(key).ok())
}

/// Тот же резолв, но с ЯВНЫМ источником переменных окружения.
///
/// # Зачем это существует
///
/// `std::env` — process-global. `cargo test` гоняет тесты одного бинаря в
/// НЕСКОЛЬКО ПОТОКОВ, поэтому тест, выставляющий `DEVFORGE_PWA=1` (матрица
/// env), и тест, утверждающий «`--bitrix` не включает PWA», в полном прогоне
/// пересекались во времени — и второй падал раз в несколько запусков. Guard
/// вида `if env::var(..).is_err()` окно сужает, но не закрывает: между
/// проверкой и вызовом `resolve` переменную успевает выставить соседний поток.
///
/// Здесь окно закрыто целиком: тест передаёт СВОЙ источник (обычно пустой), и
/// глобального окружения резолв не касается вовсе. Продовый путь по-прежнему
/// один — [`resolve`].
///
/// `lookup` возвращает `Option<String>`: `None` означает «переменной нет», что
/// для всех opt-in флагов равно «выключено».
pub fn resolve_with_env(
    cli_opts: &RunOptions,
    file_cfg: Option<&ServerConfig>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> EffectiveConfig {
    // remote_mode: ТОЛЬКО CLI-флаг. Файл больше не подразумевает remote.
    let remote_mode = cli_opts.remote;

    // Port: CLI > file > default.
    // ВАЖНО: cli_opts.port это уже разрешённое значение (DEFAULT_PORT, если
    // юзер ничего не ввёл) — но мы хотим, чтобы файл смог его переопределить
    // только когда пользователь не ввёл --port явно. К сожалению, текущий
    // парсер не различает «дефолт» и «явный default». Поэтому для Phase 1
    // мы трактуем «cli.port == DEFAULT_PORT» как «не задано». Это совместимо
    // с интуицией пользователя: если он явно вводит --port 7331, то это и
    // есть default — поведение идентично.
    let port = if cli_opts.port != DEFAULT_PORT {
        cli_opts.port
    } else {
        file_cfg.and_then(|f| f.port).unwrap_or(DEFAULT_PORT)
    };

    // Bind: CLI > file > default-by-mode.
    let bind_explicit = cli_opts
        .bind
        .clone()
        .or_else(|| file_cfg.and_then(|f| f.bind.clone()));

    let bind = if remote_mode {
        bind_explicit.unwrap_or_else(|| "0.0.0.0".to_string())
    } else {
        // Legacy localhost — bind ВСЕГДА 127.0.0.1, даже если файл/CLI
        // указали что-то ещё (так как remote_mode=false → пользователь не
        // включал публичный режим). Это спасает от случайного открытия
        // сервера наружу без --remote.
        "127.0.0.1".to_string()
    };

    // Token: CLI (включая env, который CLI-парсер подмешал) > file.
    // В legacy localhost-режиме токен не нужен — стираем (auth middleware
    // не включится, и frontend всё равно его не будет посылать).
    let auth_token = if remote_mode {
        cli_opts
            .token
            .clone()
            .or_else(|| file_cfg.and_then(|f| f.auth_token.clone()))
    } else {
        None
    };

    // PWA opt-in: CLI (--pwa) > file (pwa: true) > env (DEVFORGE_PWA) > default(false).
    // CLI-флаг булев (true только при наличии), поэтому «не задано» = false —
    // в этом случае спускаемся к файлу, затем env, затем default. Любой из
    // источников, давший true, включает режим (логическое ИЛИ по убыванию
    // приоритета; для bool-флага без «явного false» это эквивалентно цепочке
    // приоритетов).
    let pwa_enabled = cli_opts.pwa
        || file_cfg.and_then(|f| f.pwa).unwrap_or(false)
        || lookup(ENV_PWA)
            .map(|v| env_flag_is_truthy(&v))
            .unwrap_or(false);

    // Telegram opt-in: та же механика, что у PWA —
    // CLI (--telegram) > file (telegram: true) > env (DEVFORGE_TELEGRAM) >
    // default(false).
    let telegram_enabled = cli_opts.telegram
        || file_cfg.and_then(|f| f.telegram).unwrap_or(false)
        || lookup(ENV_TELEGRAM)
            .map(|v| env_flag_is_truthy(&v))
            .unwrap_or(false);

    // VK opt-in: та же механика —
    // CLI (--vk) > file (vk: true) > env (DEVFORGE_VK) > default(false).
    let vk_enabled = cli_opts.vk
        || file_cfg.and_then(|f| f.vk).unwrap_or(false)
        || lookup(ENV_VK)
            .map(|v| env_flag_is_truthy(&v))
            .unwrap_or(false);

    // Bitrix24 opt-in: та же механика —
    // CLI (--bitrix) > file (bitrix: true) > env (DEVFORGE_BITRIX) >
    // default(false).
    let bitrix_enabled = cli_opts.bitrix
        || file_cfg.and_then(|f| f.bitrix).unwrap_or(false)
        || lookup(ENV_BITRIX)
            .map(|v| env_flag_is_truthy(&v))
            .unwrap_or(false);

    // Встречи opt-in: та же механика —
    // CLI (--meet) > file (meet: true) > env (DEVFORGE_MEET) > default(false).
    let meet_enabled = cli_opts.meet
        || file_cfg.and_then(|f| f.meet).unwrap_or(false)
        || lookup(ENV_MEET)
            .map(|v| env_flag_is_truthy(&v))
            .unwrap_or(false);

    // Личный трекер opt-in: та же механика —
    // CLI (--tracker) > file (tracker: true) > env (DEVFORGE_TRACKER) >
    // default(false).
    let tracker_enabled = cli_opts.tracker
        || file_cfg.and_then(|f| f.tracker).unwrap_or(false)
        || lookup(ENV_TRACKER)
            .map(|v| env_flag_is_truthy(&v))
            .unwrap_or(false);

    let sites_enabled = cli_opts.sites
        || file_cfg.and_then(|f| f.sites).unwrap_or(false)
        || lookup(ENV_SITES).map(|v| env_flag_is_truthy(&v)).unwrap_or(false);

    EffectiveConfig {
        bind,
        port,
        auth_token,
        remote_mode,
        pwa_enabled,
        telegram_enabled,
        vk_enabled,
        bitrix_enabled,
        meet_enabled,
        tracker_enabled,
        sites_enabled,
    }
}

/// Сгенерировать 64-hex Bearer-token криптографически случайно.
///
/// Используется uuid::Uuid::new_v4() (2 раза по 16 random байт = 32 байта,
/// 64 hex-символа). UUID v4 строится поверх getrandom — те же гарантии,
/// что и у `rand::rngs::OsRng`, но без новой зависимости (uuid уже в
/// Cargo.toml).
pub fn generate_token_64hex() -> String {
    let a = uuid::Uuid::new_v4();
    let b = uuid::Uuid::new_v4();
    let mut s = String::with_capacity(64);
    for byte in a.as_bytes().iter().chain(b.as_bytes().iter()) {
        s.push_str(&format!("{byte:02x}"));
    }
    s
}

/// Helper: содержит ли значение `bind` непубличный/публичный адрес.
///
/// «Localhost» = `127.x.x.x` или `::1`. Всё остальное считается публичным
/// (это критерий для авто-генерации токена в `finalize_token`).
pub fn is_localhost_bind(bind: &str) -> bool {
    bind == "127.0.0.1"
        || bind == "::1"
        || bind == "localhost"
        || bind.starts_with("127.")
}

/// Внутренняя реализация finalize_token, принимающая явный путь к
/// server_config.json. Используется для unit-тестов (где HOME не туда
/// указывать неудобно) и для прод-кода через [`finalize_token`].
///
/// Возвращает `Some(token)` если remote_mode активен, иначе `None`.
/// На ошибке save пишет в stderr, но всё равно возвращает токен.
pub fn finalize_token_at(eff: &EffectiveConfig, path: &Path) -> Option<String> {
    if !eff.remote_mode {
        return None;
    }
    if let Some(existing) = &eff.auth_token {
        return Some(existing.clone());
    }

    let token = generate_token_64hex();
    let merged = match load_from(path) {
        Ok(Some(mut existing_cfg)) => {
            existing_cfg.auth_token = Some(token.clone());
            existing_cfg
        }
        _ => ServerConfig {
            auth_token: Some(token.clone()),
            bind: Some(eff.bind.clone()),
            port: Some(eff.port),
            ..Default::default()
        },
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = save_to(path, &merged) {
        eprintln!(
            "[devforge] WARNING: failed to persist auto-generated token to {}: {e:#}",
            path.display()
        );
    } else {
        eprintln!(
            "[devforge] auto-generated auth token saved to {}",
            path.display()
        );
    }
    print_auto_token_banner(&token, &eff.bind, eff.port);
    Some(token)
}

/// Финализация токена при запуске:
///
/// - Если `remote_mode=false` → ничего не делает, возвращает None.
/// - Если `auth_token` уже есть → возвращает его как есть.
/// - Если `auth_token=None` и `bind` публичный → генерирует 64-hex,
///   сохраняет в server_config.json (создавая файл), печатает big-warning
///   в stdout и возвращает Some(token).
/// - Если `auth_token=None` и `bind=127.0.0.1` (loopback) → можно опустить
///   генерацию (less critical). Для строгости генерируем и в этом случае.
///
/// **Не fail-fast**: даже если save_to упал, мы возвращаем токен — сервер
/// всё равно может работать, просто пользователь не сможет восстановить
/// токен после рестарта. Ошибка save'а печатается в stderr.
pub fn finalize_token(eff: &EffectiveConfig) -> Option<String> {
    if !eff.remote_mode {
        return None;
    }
    if let Some(existing) = &eff.auth_token {
        return Some(existing.clone());
    }
    // Резолвим путь; ошибка — печатаем warning и всё равно генерируем токен
    // (только в этой сессии).
    let path = match default_server_config_path() {
        Ok(p) => p,
        Err(e) => {
            eprintln!(
                "[devforge] WARNING: cannot resolve server_config.json path: {e:#}"
            );
            let token = generate_token_64hex();
            print_auto_token_banner(&token, &eff.bind, eff.port);
            return Some(token);
        }
    };
    finalize_token_at(eff, &path)
}

/// Phase 7 — печатает big-warning банер на старте при `--remote` и
/// non-loopback bind (0.0.0.0, 192.168.x.x, и т.п.).
///
/// Цель: пользователь должен явно увидеть, что HTTP без TLS поднят наружу.
/// Token (хотя бы в truncated виде) показывается чтобы пользователь видел,
/// что аутентификация всё-таки включена. Если token=None, бэкенд уже отказал
/// бы при старте (no-token + public bind → finalize_token авто-генерит,
/// но если каким-то образом None — печатаем «NO TOKEN — UNSAFE»).
///
/// Вызывается из `main.rs` ПОСЛЕ resolve конфигурации и ДО `axum::serve`,
/// чтобы пользователь увидел warning раньше первых запросов.
///
/// `pwa_enabled` ⇒ при включённом флаге `--pwa` добавляется отдельная строка
/// про web push: пуши с телефона/iOS требуют валидного HTTPS (reverse-proxy
/// Caddy/nginx/Traefik или Tailscale c TLS). По plain HTTP `pushManager.subscribe`
/// на телефоне не выполнится (Service Worker и Push API доступны только в
/// secure context; localhost — исключение, но удалённый телефон обращается по
/// IP/домену, а не localhost). Самоподписанный сертификат iOS не примет.
/// Строка печатается только при `pwa_enabled`, чтобы не шуметь когда PWA выкл.
pub fn print_public_bind_warning(bind: &str, port: u16, token: Option<&str>, pwa_enabled: bool) {
    if is_localhost_bind(bind) {
        return;
    }
    let token_hint = match token {
        Some(t) if t.len() >= 8 => format!("{}…{}", &t[..8], &t[t.len() - 4..]),
        Some(_) => "<short>".to_string(),
        None => "<NONE — UNSAFE>".to_string(),
    };
    println!();
    println!("╔══════════════════════════════════════════════════════════════════════════╗");
    println!("║ WARNING: DevForge is bound to a public address WITHOUT TLS              ║");
    println!("║   Bind:  {:<62} ║", format!("{bind}:{port}"));
    println!("║   Token: {:<62} ║", token_hint);
    if token.is_none() {
        println!("║   !! Bearer-auth is DISABLED and traffic is plain HTTP — DO NOT USE.    ║");
    } else {
        println!("║   Auth is on, but transport is plain HTTP. Anyone sniffing the wire     ║");
        println!("║   can capture the Bearer token. Use one of:                             ║");
        println!("║     - SSH tunnel:  ssh -L 8787:127.0.0.1:8787 user@host                 ║");
        println!("║     - WireGuard / Tailscale / ZeroTier private network                  ║");
        println!("║     - Reverse-proxy с HTTPS (Caddy / nginx / Traefik) перед devforge    ║");
    }
    if pwa_enabled {
        println!("║                                                                            ║");
        println!("║   PWA (--pwa): web push с телефона/iOS требует ВАЛИДНОГО HTTPS.         ║");
        println!("║   Service Worker и Push API работают только в secure context — по       ║");
        println!("║   plain HTTP подписка на пуши с телефона НЕ выполнится. iOS 16.4+        ║");
        println!("║   принимает только валидный серт (самоподписанный отвергается).         ║");
        println!("║   Поставьте TLS: reverse-proxy (Caddy/nginx) или Tailscale с TLS.       ║");
    }
    println!("╚══════════════════════════════════════════════════════════════════════════╝");
    println!();
}

/// Печатает big-warning банер с авто-сгенерированным токеном.
fn print_auto_token_banner(token: &str, bind: &str, port: u16) {
    let bar = "=".repeat(74);
    println!();
    println!("{bar}");
    println!(" devforge: REMOTE MODE — auth token auto-generated");
    println!("{bar}");
    println!(" Listening on: http://{bind}:{port}");
    println!(" Bearer token: {token}");
    println!();
    println!(" To connect from another machine, copy this token and add the");
    println!(" remote in your local devforge:");
    println!("   Settings → Remote servers → Add  (token=<paste>)");
    println!();
    println!(" The token has been saved to ~/.config/forge/server_config.json");
    println!(" and will be reused on subsequent runs.");
    println!("{bar}");
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tempdir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        p.push(format!("forge-srvcfg-{tag}-{pid}-{nanos}"));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn load_missing_returns_none() {
        let dir = tempdir("missing");
        let path = dir.join("server_config.json");
        let got = load_from(&path).unwrap();
        assert!(got.is_none());
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = tempdir("roundtrip");
        let path = dir.join("server_config.json");
        let cfg = ServerConfig {
            auth_token: Some("deadbeef".repeat(8)),
            bind: Some("0.0.0.0".to_string()),
            port: Some(8080),
            ..Default::default()
        };
        save_to(&path, &cfg).unwrap();
        let loaded = load_from(&path).unwrap().expect("file should exist");
        assert_eq!(loaded.auth_token.as_deref(), Some(cfg.auth_token.as_deref().unwrap()));
        assert_eq!(loaded.bind.as_deref(), Some("0.0.0.0"));
        assert_eq!(loaded.port, Some(8080));
    }

    #[test]
    fn resolve_default_is_localhost_no_auth() {
        let cli = RunOptions::default();
        let eff = resolve(&cli, None);
        assert!(!eff.remote_mode);
        assert_eq!(eff.bind, "127.0.0.1");
        assert_eq!(eff.port, DEFAULT_PORT);
        assert!(eff.auth_token.is_none());
    }

    #[test]
    fn resolve_pwa_default_false() {
        // Без --pwa, без файла, без env → pwa_enabled == false (opt-in инвариант).
        // Env DEVFORGE_PWA в CI обычно не выставлен; тест документирует дефолт.
        let cli = RunOptions::default();
        let eff = resolve(&cli, None);
        // Если в окружении выставлен DEVFORGE_PWA, пропускаем строгую проверку
        // (тест-as-spec, не должен флапать на чужом env).
        if std::env::var(ENV_PWA).is_err() {
            assert!(!eff.pwa_enabled, "default без источников → false");
        }
    }

    #[test]
    fn resolve_pwa_cli_flag_enables() {
        let cli = RunOptions {
            pwa: true,
            ..Default::default()
        };
        let eff = resolve(&cli, None);
        assert!(eff.pwa_enabled, "--pwa → pwa_enabled true");
    }

    #[test]
    fn resolve_pwa_file_enables_without_cli() {
        // CLI без --pwa, но файл говорит pwa: true → включено (file-источник).
        let cli = RunOptions::default();
        let file = ServerConfig {
            pwa: Some(true),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.pwa_enabled, "file pwa:true включает PWA");
    }

    #[test]
    fn resolve_pwa_file_false_stays_off() {
        let cli = RunOptions::default();
        let file = ServerConfig {
            pwa: Some(false),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        if std::env::var(ENV_PWA).is_err() {
            assert!(!eff.pwa_enabled, "file pwa:false → off");
        }
    }

    // =========================================================================
    // Telegram-резолюция — та же матрица приоритетов, что у PWA:
    // CLI (--telegram) > file (telegram: true) > env (DEVFORGE_TELEGRAM) >
    // default(false).
    //
    // ENV-предупреждение то же, что для PWA: DEVFORGE_TELEGRAM process-global,
    // поэтому все env-мутации собраны в одном последовательном тесте
    // `telegram_env_matrix`, а не-env тесты защищены guard'ом
    // `if env::var(ENV_TELEGRAM).is_err()` — так они не флапают ни от чужого
    // окружения, ни параллельно с PWA-тестами (переменные разные).
    // =========================================================================

    #[test]
    fn resolve_telegram_default_false() {
        let cli = RunOptions::default();
        let eff = resolve(&cli, None);
        if std::env::var(ENV_TELEGRAM).is_err() {
            assert!(!eff.telegram_enabled, "default без источников → false");
        }
    }

    #[test]
    fn resolve_telegram_cli_flag_enables() {
        let cli = RunOptions {
            telegram: true,
            ..Default::default()
        };
        let eff = resolve(&cli, None);
        assert!(eff.telegram_enabled, "--telegram → telegram_enabled true");
        assert!(!eff.pwa_enabled, "--telegram не включает PWA");
    }

    #[test]
    fn resolve_telegram_file_enables_without_cli() {
        let cli = RunOptions::default();
        let file = ServerConfig {
            telegram: Some(true),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.telegram_enabled, "file telegram:true включает плагин");
    }

    #[test]
    fn resolve_telegram_cli_true_overrides_file_false() {
        let cli = RunOptions {
            telegram: true,
            ..Default::default()
        };
        let file = ServerConfig {
            telegram: Some(false),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.telegram_enabled, "CLI true перебивает file false");
    }

    #[test]
    fn resolve_telegram_file_false_stays_off() {
        let cli = RunOptions::default();
        let file = ServerConfig {
            telegram: Some(false),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        if std::env::var(ENV_TELEGRAM).is_err() {
            assert!(!eff.telegram_enabled, "file telegram:false → off");
        }
    }

    /// Флаги плагинов независимы: --pwa не включает Telegram и наоборот.
    #[test]
    fn resolve_pwa_and_telegram_are_independent() {
        let only_pwa = resolve(
            &RunOptions {
                pwa: true,
                ..Default::default()
            },
            None,
        );
        assert!(only_pwa.pwa_enabled);
        if std::env::var(ENV_TELEGRAM).is_err() {
            assert!(!only_pwa.telegram_enabled, "--pwa не включает Telegram");
        }

        let both = resolve(
            &RunOptions {
                pwa: true,
                telegram: true,
                ..Default::default()
            },
            None,
        );
        assert!(both.pwa_enabled && both.telegram_enabled);
    }

    /// Все env-зависимые проверки Telegram — в одном последовательном тесте
    /// с восстановлением окружения (см. комментарий выше).
    #[test]
    fn telegram_env_matrix() {
        let saved = std::env::var(ENV_TELEGRAM).ok();

        // env=1 без CLI/file → включено.
        std::env::set_var(ENV_TELEGRAM, "1");
        assert!(
            resolve(&RunOptions::default(), None).telegram_enabled,
            "env=1 включает"
        );

        // Резолюция — ИЛИ: truthy env побеждает file:false.
        std::env::set_var(ENV_TELEGRAM, "true");
        let file_false = ServerConfig {
            telegram: Some(false),
            ..Default::default()
        };
        assert!(
            resolve(&RunOptions::default(), Some(&file_false)).telegram_enabled,
            "truthy env включает несмотря на file:false"
        );

        // Мусор в env не включает.
        for junk in ["nope", "0", "false", "", "2"] {
            std::env::set_var(ENV_TELEGRAM, junk);
            assert!(
                !resolve(&RunOptions::default(), None).telegram_enabled,
                "мусорный env {junk:?} не включает плагин"
            );
        }

        // CLI побеждает env=0 и file:false.
        std::env::set_var(ENV_TELEGRAM, "0");
        let cli_tg = RunOptions {
            telegram: true,
            ..Default::default()
        };
        assert!(
            resolve(&cli_tg, Some(&file_false)).telegram_enabled,
            "CLI true побеждает env=0 и file:false"
        );

        // env снят → default false; file:true достаточно.
        std::env::remove_var(ENV_TELEGRAM);
        assert!(!resolve(&RunOptions::default(), None).telegram_enabled);
        let file_true = ServerConfig {
            telegram: Some(true),
            ..Default::default()
        };
        assert!(resolve(&RunOptions::default(), Some(&file_true)).telegram_enabled);

        match saved {
            Some(v) => std::env::set_var(ENV_TELEGRAM, v),
            None => std::env::remove_var(ENV_TELEGRAM),
        }
    }

    // =========================================================================
    // VK-резолюция — та же матрица приоритетов, что у PWA и Telegram:
    // CLI (--vk) > file (vk: true) > env (DEVFORGE_VK) > default(false).
    // Env-зависимые проверки собраны в один последовательный тест
    // `vk_env_matrix` (std::env — process-global), а не-env тесты защищены
    // проверкой отсутствия переменной.
    // =========================================================================

    #[test]
    fn resolve_vk_default_false() {
        if std::env::var(ENV_VK).is_err() {
            let eff = resolve(&RunOptions::default(), None);
            assert!(!eff.vk_enabled, "default без источников → false");
        }
    }

    #[test]
    fn resolve_vk_cli_flag_enables() {
        let cli = RunOptions {
            vk: true,
            ..Default::default()
        };
        let eff = resolve(&cli, None);
        assert!(eff.vk_enabled, "--vk → vk_enabled true");
        assert!(!eff.pwa_enabled, "--vk не включает PWA");
    }

    #[test]
    fn resolve_vk_file_enables_without_cli() {
        let file = ServerConfig {
            vk: Some(true),
            ..Default::default()
        };
        let eff = resolve(&RunOptions::default(), Some(&file));
        assert!(eff.vk_enabled, "file vk:true включает плагин");
    }

    #[test]
    fn resolve_vk_cli_true_overrides_file_false() {
        let cli = RunOptions {
            vk: true,
            ..Default::default()
        };
        let file = ServerConfig {
            vk: Some(false),
            ..Default::default()
        };
        assert!(
            resolve(&cli, Some(&file)).vk_enabled,
            "CLI true перебивает file false"
        );
    }

    #[test]
    fn resolve_vk_file_false_stays_off() {
        let file = ServerConfig {
            vk: Some(false),
            ..Default::default()
        };
        if std::env::var(ENV_VK).is_err() {
            assert!(
                !resolve(&RunOptions::default(), Some(&file)).vk_enabled,
                "file vk:false → off"
            );
        }
    }

    /// Три opt-in фичи независимы: включение одной не должно включать
    /// остальные. Ловит копипасту вида `vk_enabled = cli_opts.telegram`.
    #[test]
    fn resolve_pwa_telegram_and_vk_are_independent() {
        if std::env::var(ENV_VK).is_ok() || std::env::var(ENV_TELEGRAM).is_ok() {
            return;
        }
        let only_vk = resolve(
            &RunOptions {
                vk: true,
                ..Default::default()
            },
            None,
        );
        assert!(only_vk.vk_enabled);
        assert!(!only_vk.telegram_enabled, "--vk не включает Telegram");
        assert!(!only_vk.pwa_enabled, "--vk не включает PWA");

        let only_tg = resolve(
            &RunOptions {
                telegram: true,
                ..Default::default()
            },
            None,
        );
        assert!(only_tg.telegram_enabled);
        assert!(!only_tg.vk_enabled, "--telegram не включает VK");

        let all = resolve(
            &RunOptions {
                pwa: true,
                telegram: true,
                vk: true,
                ..Default::default()
            },
            None,
        );
        assert!(all.pwa_enabled && all.telegram_enabled && all.vk_enabled);
    }

    /// Все env-зависимые проверки VK — в одном последовательном тесте с
    /// восстановлением окружения.
    #[test]
    fn vk_env_matrix() {
        let saved = std::env::var(ENV_VK).ok();

        // env=1 без CLI/file → включено.
        std::env::set_var(ENV_VK, "1");
        assert!(
            resolve(&RunOptions::default(), None).vk_enabled,
            "env=1 включает"
        );

        // Резолюция — ИЛИ: truthy env побеждает file:false.
        std::env::set_var(ENV_VK, "true");
        let file_false = ServerConfig {
            vk: Some(false),
            ..Default::default()
        };
        assert!(
            resolve(&RunOptions::default(), Some(&file_false)).vk_enabled,
            "truthy env включает несмотря на file:false"
        );

        // Мусор в env не включает.
        for junk in ["nope", "0", "false", "", "2"] {
            std::env::set_var(ENV_VK, junk);
            assert!(
                !resolve(&RunOptions::default(), None).vk_enabled,
                "мусорный env {junk:?} не включает плагин"
            );
        }

        // CLI побеждает env=0 и file:false.
        std::env::set_var(ENV_VK, "0");
        let cli_vk = RunOptions {
            vk: true,
            ..Default::default()
        };
        assert!(
            resolve(&cli_vk, Some(&file_false)).vk_enabled,
            "CLI true побеждает env=0 и file:false"
        );

        // env снят → default false; file:true достаточно.
        std::env::remove_var(ENV_VK);
        assert!(!resolve(&RunOptions::default(), None).vk_enabled);
        let file_true = ServerConfig {
            vk: Some(true),
            ..Default::default()
        };
        assert!(resolve(&RunOptions::default(), Some(&file_true)).vk_enabled);

        match saved {
            Some(v) => std::env::set_var(ENV_VK, v),
            None => std::env::remove_var(ENV_VK),
        }
    }

    /// ПУСТОЕ окружение — источник переменных для не-env тестов Bitrix24.
    ///
    /// Соседи (PWA, Telegram, VK) защищаются guard'ом
    /// `if env::var(..).is_err()`, и этого НЕ ДОСТАТОЧНО: `cargo test` гоняет
    /// тесты одного бинаря в несколько потоков, а `pwa_env_matrix` выставляет
    /// `DEVFORGE_PWA=1` process-global. Между guard'ом и вызовом `resolve`
    /// переменная успевает появиться, и утверждение «`--bitrix` не включает
    /// PWA» падало раз в несколько полных прогонов.
    ///
    /// Явный источник закрывает окно целиком: резолв не касается глобального
    /// окружения вовсе. Продовый путь при этом остаётся ровно один — `resolve`.
    fn no_env(_key: &str) -> Option<String> {
        None
    }

    #[test]
    fn resolve_bitrix_default_false() {
        let eff = resolve_with_env(&RunOptions::default(), None, &no_env);
        assert!(!eff.bitrix_enabled, "default без источников → false");
    }

    #[test]
    fn resolve_bitrix_cli_flag_enables() {
        let cli = RunOptions {
            bitrix: true,
            ..Default::default()
        };
        let eff = resolve_with_env(&cli, None, &no_env);
        assert!(eff.bitrix_enabled, "--bitrix → bitrix_enabled true");
        assert!(!eff.pwa_enabled, "--bitrix не включает PWA");
    }

    #[test]
    fn resolve_bitrix_file_enables_without_cli() {
        let file = ServerConfig {
            bitrix: Some(true),
            ..Default::default()
        };
        let eff = resolve_with_env(&RunOptions::default(), Some(&file), &no_env);
        assert!(eff.bitrix_enabled, "file bitrix:true включает плагин");
    }

    #[test]
    fn resolve_bitrix_cli_true_overrides_file_false() {
        let cli = RunOptions {
            bitrix: true,
            ..Default::default()
        };
        let file = ServerConfig {
            bitrix: Some(false),
            ..Default::default()
        };
        assert!(
            resolve_with_env(&cli, Some(&file), &no_env).bitrix_enabled,
            "CLI true побеждает file:false"
        );
    }

    /// `file: false` не включает плагин — и это видно БЕЗ оглядки на
    /// окружение машины.
    #[test]
    fn resolve_bitrix_file_false_stays_off() {
        let file = ServerConfig {
            bitrix: Some(false),
            ..Default::default()
        };
        let eff = resolve_with_env(&RunOptions::default(), Some(&file), &no_env);
        assert!(!eff.bitrix_enabled, "file bitrix:false → off");
    }

    /// Четыре opt-in фичи независимы: включение одной не должно включать
    /// остальные. Ловит копипасту вида `bitrix_enabled = cli_opts.vk`.
    ///
    /// Окружение ЯВНО пустое — иначе тест зависел бы от того, что в этот
    /// момент выставили соседние потоки.
    #[test]
    fn resolve_bitrix_is_independent_of_the_other_plugins() {
        let only_b24 = resolve_with_env(
            &RunOptions {
                bitrix: true,
                ..Default::default()
            },
            None,
            &no_env,
        );
        assert!(only_b24.bitrix_enabled);
        assert!(!only_b24.vk_enabled, "--bitrix не включает VK");
        assert!(!only_b24.telegram_enabled, "--bitrix не включает Telegram");
        assert!(!only_b24.pwa_enabled, "--bitrix не включает PWA");

        let only_vk = resolve_with_env(
            &RunOptions {
                vk: true,
                ..Default::default()
            },
            None,
            &no_env,
        );
        assert!(!only_vk.bitrix_enabled, "--vk не включает Bitrix24");

        let all = resolve_with_env(
            &RunOptions {
                pwa: true,
                telegram: true,
                vk: true,
                bitrix: true,
                ..Default::default()
            },
            None,
            &no_env,
        );
        assert!(
            all.pwa_enabled && all.telegram_enabled && all.vk_enabled && all.bitrix_enabled
        );
    }

    /// Матрица env-резолюции Bitrix24 — на ЯВНОМ источнике переменных.
    ///
    /// Глобального окружения тест не трогает вовсе: `std::env::set_var` в
    /// многопоточном тестовом бинаре — это гонка не только с соседними
    /// проверками, но и с чужими крейтами того же прогона. Что резолв
    /// действительно читает процессное окружение, проверяет отдельный тест
    /// ниже.
    #[test]
    fn bitrix_env_matrix() {
        /// Источник, отдающий значение ТОЛЬКО для `DEVFORGE_BITRIX`.
        fn env_with(value: &'static str) -> impl Fn(&str) -> Option<String> {
            move |key: &str| (key == ENV_BITRIX).then(|| value.to_string())
        }

        // env=1 без CLI/file → включено.
        assert!(
            resolve_with_env(&RunOptions::default(), None, &env_with("1")).bitrix_enabled,
            "env=1 включает"
        );

        // Резолюция — ИЛИ: truthy env побеждает file:false.
        let file_false = ServerConfig {
            bitrix: Some(false),
            ..Default::default()
        };
        assert!(
            resolve_with_env(&RunOptions::default(), Some(&file_false), &env_with("true"))
                .bitrix_enabled,
            "truthy env включает несмотря на file:false"
        );

        // Мусор в env не включает.
        for junk in ["nope", "0", "false", "", "2"] {
            let lookup = move |key: &str| (key == ENV_BITRIX).then(|| junk.to_string());
            assert!(
                !resolve_with_env(&RunOptions::default(), None, &lookup).bitrix_enabled,
                "мусорный env {junk:?} не включает плагин"
            );
        }

        // CLI побеждает env=0 и file:false.
        let cli_b24 = RunOptions {
            bitrix: true,
            ..Default::default()
        };
        assert!(
            resolve_with_env(&cli_b24, Some(&file_false), &env_with("0")).bitrix_enabled,
            "CLI true побеждает env=0 и file:false"
        );

        // Переменной нет → default false; file:true достаточно.
        assert!(!resolve_with_env(&RunOptions::default(), None, &no_env).bitrix_enabled);
        let file_true = ServerConfig {
            bitrix: Some(true),
            ..Default::default()
        };
        assert!(resolve_with_env(&RunOptions::default(), Some(&file_true), &no_env).bitrix_enabled);

        // Переменная ЧУЖОГО плагина Bitrix24 не включает.
        let vk_env = |key: &str| (key == ENV_VK).then(|| "1".to_string());
        let eff = resolve_with_env(&RunOptions::default(), None, &vk_env);
        assert!(eff.vk_enabled && !eff.bitrix_enabled, "DEVFORGE_VK не включает Bitrix24");
    }

    /// `resolve` действительно читает процессное окружение — иначе
    // --- плагин встреч ---------------------------------------------------

    /// `--meet` и `DEVFORGE_MEET` обязаны давать ОДИН И ТОТ ЖЕ результат:
    /// иначе `devforge run --meet` и запуск через окружение вели бы себя
    /// по-разному, и разница вскрылась бы только у пользователя.
    #[test]
    fn meet_cli_and_env_agree() {
        let no_env = |_: &str| None;
        let cli = RunOptions {
            meet: true,
            ..RunOptions::default()
        };
        let via_cli = resolve_with_env(&cli, None, &no_env);

        let env_meet = |key: &str| (key == ENV_MEET).then(|| "1".to_string());
        let via_env = resolve_with_env(&RunOptions::default(), None, &env_meet);

        assert!(via_cli.meet_enabled);
        assert!(via_env.meet_enabled);
        assert_eq!(via_cli.bind, via_env.bind);
        assert_eq!(via_cli.port, via_env.port);
        assert_eq!(via_cli.remote_mode, via_env.remote_mode);
        assert_eq!(via_cli.pwa_enabled, via_env.pwa_enabled);
        assert_eq!(via_cli.telegram_enabled, via_env.telegram_enabled);
        assert_eq!(via_cli.vk_enabled, via_env.vk_enabled);
        assert_eq!(via_cli.bitrix_enabled, via_env.bitrix_enabled);
    }

    #[test]
    fn resolve_meet_default_false() {
        let no_env = |_: &str| None;
        assert!(!resolve_with_env(&RunOptions::default(), None, &no_env).meet_enabled);
    }

    /// Приоритет ровно как у существующих флагов: CLI > file > env > default.
    #[test]
    fn meet_priority_matches_the_other_plugins() {
        let no_env = |_: &str| None;
        let env_meet = |key: &str| (key == ENV_MEET).then(|| "1".to_string());

        // file включает без CLI.
        let file_true = ServerConfig {
            meet: Some(true),
            ..ServerConfig::default()
        };
        assert!(resolve_with_env(&RunOptions::default(), Some(&file_true), &no_env).meet_enabled);

        // file: false не гасит CLI.
        let file_false = ServerConfig {
            meet: Some(false),
            ..ServerConfig::default()
        };
        let cli = RunOptions {
            meet: true,
            ..RunOptions::default()
        };
        assert!(resolve_with_env(&cli, Some(&file_false), &no_env).meet_enabled);

        // file: false без CLI и без env — выключено.
        assert!(!resolve_with_env(&RunOptions::default(), Some(&file_false), &no_env).meet_enabled);

        // env включает при пустых CLI и файле.
        assert!(resolve_with_env(&RunOptions::default(), None, &env_meet).meet_enabled);

        // Мусор в переменной не включает.
        let junk = |key: &str| (key == ENV_MEET).then(|| "maybe".to_string());
        assert!(!resolve_with_env(&RunOptions::default(), None, &junk).meet_enabled);
    }

    /// Приоритет источников у трекера обязан совпадать с остальными
    /// плагинами: CLI (--tracker) > file (tracker: true) > env
    /// (DEVFORGE_TRACKER) > default(false).
    #[test]
    fn tracker_priority_matches_the_other_plugins() {
        let no_env = |_: &str| None;
        let env_tracker = |key: &str| (key == ENV_TRACKER).then(|| "1".to_string());

        // Умолчание — выключено.
        assert!(!resolve_with_env(&RunOptions::default(), None, &no_env).tracker_enabled);

        // file включает без CLI.
        let file_true = ServerConfig {
            tracker: Some(true),
            ..ServerConfig::default()
        };
        assert!(
            resolve_with_env(&RunOptions::default(), Some(&file_true), &no_env).tracker_enabled
        );

        // file: false не гасит CLI.
        let file_false = ServerConfig {
            tracker: Some(false),
            ..ServerConfig::default()
        };
        let cli = RunOptions {
            tracker: true,
            ..RunOptions::default()
        };
        assert!(resolve_with_env(&cli, Some(&file_false), &no_env).tracker_enabled);

        // file: false без CLI и без env — выключено.
        assert!(
            !resolve_with_env(&RunOptions::default(), Some(&file_false), &no_env).tracker_enabled
        );

        // env включает при пустых CLI и файле.
        assert!(resolve_with_env(&RunOptions::default(), None, &env_tracker).tracker_enabled);

        // Мусор в переменной не включает.
        let junk = |key: &str| (key == ENV_TRACKER).then(|| "maybe".to_string());
        assert!(!resolve_with_env(&RunOptions::default(), None, &junk).tracker_enabled);
    }

    /// `--tracker` и `DEVFORGE_TRACKER` обязаны давать ОДИН И ТОТ ЖЕ
    /// результат: иначе запуск через окружение вёл бы себя иначе, чем через
    /// флаг, а причина расхождения нигде бы не проявилась.
    #[test]
    fn tracker_cli_and_env_agree() {
        let no_env = |_: &str| None;
        let via_cli = resolve_with_env(
            &RunOptions {
                tracker: true,
                ..RunOptions::default()
            },
            None,
            &no_env,
        );
        let env_tracker = |key: &str| (key == ENV_TRACKER).then(|| "1".to_string());
        let via_env = resolve_with_env(&RunOptions::default(), None, &env_tracker);
        assert!(via_cli.tracker_enabled);
        assert!(via_env.tracker_enabled);
    }

    /// Ловит копипасту вида `tracker_enabled = cli_opts.meet`.
    #[test]
    fn resolve_tracker_is_independent_of_the_other_plugins() {
        let no_env = |_: &str| None;
        let only_tracker = resolve_with_env(
            &RunOptions {
                tracker: true,
                ..RunOptions::default()
            },
            None,
            &no_env,
        );
        assert!(only_tracker.tracker_enabled);
        assert!(!only_tracker.meet_enabled, "--tracker не включает встречи");
        assert!(!only_tracker.bitrix_enabled, "--tracker не включает Bitrix24");
        assert!(!only_tracker.vk_enabled, "--tracker не включает VK");
        assert!(
            !only_tracker.telegram_enabled,
            "--tracker не включает Telegram"
        );
        assert!(!only_tracker.pwa_enabled, "--tracker не включает PWA");

        let only_meet = resolve_with_env(
            &RunOptions {
                meet: true,
                ..RunOptions::default()
            },
            None,
            &no_env,
        );
        assert!(!only_meet.tracker_enabled, "--meet не включает трекер");
    }

    /// Единственный тест, трогающий `DEVFORGE_TRACKER` глобально: без него
    /// [`resolve_with_env`] проверял бы сам себя, а настоящее чтение
    /// окружения в [`resolve`] осталось бы непокрытым. Окружение
    /// восстанавливается.
    #[test]
    #[ignore = "мутирует глобальное окружение; запускать отдельно"]
    fn resolve_reads_the_tracker_variable_from_the_process_environment() {
        let saved = std::env::var(ENV_TRACKER).ok();
        std::env::set_var(ENV_TRACKER, "1");
        assert!(
            resolve(&RunOptions::default(), None).tracker_enabled,
            "resolve обязан читать DEVFORGE_TRACKER"
        );
        std::env::remove_var(ENV_TRACKER);
        assert!(!resolve(&RunOptions::default(), None).tracker_enabled);
        match saved {
            Some(v) => std::env::set_var(ENV_TRACKER, v),
            None => std::env::remove_var(ENV_TRACKER),
        }
    }

    /// Ловит копипасту вида `meet_enabled = cli_opts.bitrix`.
    #[test]
    fn resolve_meet_is_independent_of_the_other_plugins() {
        let no_env = |_: &str| None;
        let only_meet = resolve_with_env(
            &RunOptions {
                meet: true,
                ..RunOptions::default()
            },
            None,
            &no_env,
        );
        assert!(only_meet.meet_enabled);
        assert!(!only_meet.bitrix_enabled, "--meet не включает Bitrix24");
        assert!(!only_meet.vk_enabled, "--meet не включает VK");
        assert!(!only_meet.telegram_enabled, "--meet не включает Telegram");
        assert!(!only_meet.pwa_enabled, "--meet не включает PWA");

        let only_b24 = resolve_with_env(
            &RunOptions {
                bitrix: true,
                ..RunOptions::default()
            },
            None,
            &no_env,
        );
        assert!(!only_b24.meet_enabled, "--bitrix не включает плагин встреч");
    }

    /// Единственный тест, трогающий `DEVFORGE_MEET` глобально: без него
    /// [`resolve_with_env`] проверял бы сам себя, а настоящее чтение
    /// окружения в [`resolve`] осталось бы непокрытым. Окружение
    /// восстанавливается.
    #[test]
    #[ignore = "мутирует глобальное окружение; запускать отдельно"]
    fn resolve_reads_the_meet_variable_from_the_process_environment() {
        let saved = std::env::var(ENV_MEET).ok();
        std::env::set_var(ENV_MEET, "1");
        assert!(
            resolve(&RunOptions::default(), None).meet_enabled,
            "resolve обязан читать DEVFORGE_MEET"
        );
        std::env::remove_var(ENV_MEET);
        assert!(!resolve(&RunOptions::default(), None).meet_enabled);
        match saved {
            Some(v) => std::env::set_var(ENV_MEET, v),
            None => std::env::remove_var(ENV_MEET),
        }
    }

    /// [`resolve_with_env`] проверял бы сам себя, а `DEVFORGE_BITRIX` не
    /// работал бы вовсе.
    ///
    /// ЕДИНСТВЕННЫЙ тест, трогающий `DEVFORGE_BITRIX` глобально; окружение
    /// восстанавливается. Остальные проверки Bitrix24 переведены на явный
    /// источник и от него не зависят.
    #[test]
    fn resolve_reads_the_bitrix_variable_from_the_process_environment() {
        let saved = std::env::var(ENV_BITRIX).ok();

        std::env::set_var(ENV_BITRIX, "1");
        assert!(
            resolve(&RunOptions::default(), None).bitrix_enabled,
            "resolve обязан читать DEVFORGE_BITRIX"
        );

        std::env::remove_var(ENV_BITRIX);
        assert!(!resolve(&RunOptions::default(), None).bitrix_enabled);

        match saved {
            Some(v) => std::env::set_var(ENV_BITRIX, v),
            None => std::env::remove_var(ENV_BITRIX),
        }
    }

    #[test]
    fn env_flag_is_truthy_matrix() {
        assert!(env_flag_is_truthy("1"));
        assert!(env_flag_is_truthy("true"));
        assert!(env_flag_is_truthy("TRUE"));
        assert!(env_flag_is_truthy("Yes"));
        assert!(env_flag_is_truthy(" on "));
        assert!(!env_flag_is_truthy("0"));
        assert!(!env_flag_is_truthy("false"));
        assert!(!env_flag_is_truthy(""));
        assert!(!env_flag_is_truthy("nope"));
    }

    #[test]
    fn resolve_cli_remote_without_token() {
        let cli = RunOptions {
            remote: true,
            ..Default::default()
        };
        let eff = resolve(&cli, None);
        assert!(eff.remote_mode);
        assert_eq!(eff.bind, "0.0.0.0");
        assert!(eff.auth_token.is_none()); // ещё не сгенерён, это finalize_token делает
    }

    #[test]
    fn resolve_cli_overrides_file() {
        let cli = RunOptions {
            port: 9000,
            remote: true,
            bind: Some("192.168.1.5".into()),
            token: Some("cli-token".into()),
            ..Default::default()
        };
        let file = ServerConfig {
            auth_token: Some("file-token".into()),
            bind: Some("0.0.0.0".into()),
            port: Some(8888),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.remote_mode);
        assert_eq!(eff.bind, "192.168.1.5");
        assert_eq!(eff.port, 9000);
        assert_eq!(eff.auth_token.as_deref(), Some("cli-token"));
    }

    #[test]
    fn resolve_file_supplies_token_when_cli_lacks() {
        let cli = RunOptions {
            remote: true,
            ..Default::default()
        };
        let file = ServerConfig {
            auth_token: Some("file-token".into()),
            bind: None,
            port: None,
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.remote_mode);
        assert_eq!(eff.auth_token.as_deref(), Some("file-token"));
        assert_eq!(eff.bind, "0.0.0.0"); // default-by-remote
    }

    #[test]
    fn resolve_file_does_not_imply_remote_without_cli_flag() {
        // CLI без --remote, в файле есть auth_token/bind — но remote_mode
        // должен ОСТАВАТЬСЯ false. Раньше тут было auto-remote, но это
        // сбивало с толку: cargo run после одного --remote запускал
        // публичный сервер без явного флага. См. resolve().
        let cli = RunOptions::default();
        let file = ServerConfig {
            auth_token: Some("auto".into()),
            bind: Some("0.0.0.0".into()),
            port: None,
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(!eff.remote_mode);
        assert_eq!(eff.bind, "127.0.0.1");
        // Токен в legacy localhost-mode стирается (см. resolve).
        assert!(eff.auth_token.is_none());
    }

    #[test]
    fn resolve_non_remote_strips_token() {
        // Если файл не подразумевает remote (нет auth_token и bind) — то
        // и без --remote сервер локальный, token=None. После изменения в
        // resolve() поведение «implies_remote» больше не активируется
        // автоматически, поэтому даже при auth_token=Some/bind=Some в
        // файле без CLI флага --remote получим localhost-mode.
        let cli = RunOptions {
            port: 9000,
            remote: false,
            ..Default::default()
        };
        let file = ServerConfig {
            auth_token: None,
            bind: None,
            port: Some(8000),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(!eff.remote_mode);
        assert_eq!(eff.bind, "127.0.0.1");
        assert!(eff.auth_token.is_none());
        // CLI port (9000) > file (8000)
        assert_eq!(eff.port, 9000);
    }

    #[test]
    fn resolve_default_port_lets_file_win() {
        let cli = RunOptions::default(); // port=DEFAULT_PORT
        let file = ServerConfig {
            port: Some(5000),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert_eq!(eff.port, 5000);
    }

    #[test]
    fn generate_token_format() {
        let t = generate_token_64hex();
        assert_eq!(t.len(), 64);
        assert!(t.chars().all(|c| c.is_ascii_hexdigit()));
        // Два независимых вызова не должны совпадать.
        let t2 = generate_token_64hex();
        assert_ne!(t, t2);
    }

    #[test]
    fn is_localhost_bind_matrix() {
        assert!(is_localhost_bind("127.0.0.1"));
        assert!(is_localhost_bind("127.0.0.5"));
        assert!(is_localhost_bind("::1"));
        assert!(is_localhost_bind("localhost"));
        assert!(!is_localhost_bind("0.0.0.0"));
        assert!(!is_localhost_bind("192.168.1.5"));
    }

    #[test]
    fn env_var_name_constant() {
        // Защита от случайного переименования: тест-документация.
        assert_eq!(ENV_AUTH_TOKEN, "DEVFORGE_AUTH_TOKEN");
    }

    #[test]
    fn finalize_token_noop_when_non_remote() {
        let dir = tempdir("finalize-noop");
        let path = dir.join("server_config.json");
        let eff = EffectiveConfig {
            bind: "127.0.0.1".into(),
            port: DEFAULT_PORT,
            auth_token: None,
            remote_mode: false,
            pwa_enabled: false,
            telegram_enabled: false,
            vk_enabled: false,
            bitrix_enabled: false,
            meet_enabled: false,
            tracker_enabled: false,
            sites_enabled: false,
        };
        let got = finalize_token_at(&eff, &path);
        assert!(got.is_none(), "non-remote → no token");
        assert!(!path.exists(), "non-remote → no file write");
    }

    #[test]
    fn finalize_token_preserves_existing() {
        let dir = tempdir("finalize-preserve");
        let path = dir.join("server_config.json");
        let eff = EffectiveConfig {
            bind: "0.0.0.0".into(),
            port: 7331,
            auth_token: Some("existing-token".into()),
            remote_mode: true,
            pwa_enabled: false,
            telegram_enabled: false,
            vk_enabled: false,
            bitrix_enabled: false,
            meet_enabled: false,
            tracker_enabled: false,
            sites_enabled: false,
        };
        let got = finalize_token_at(&eff, &path).expect("token preserved");
        assert_eq!(got, "existing-token");
        // Существующий токен не должен триггерить запись файла.
        assert!(!path.exists(), "existing token → no file write");
    }

    #[test]
    fn finalize_token_autogen_writes_file() {
        let dir = tempdir("finalize-autogen");
        let path = dir.join("server_config.json");
        let eff = EffectiveConfig {
            bind: "0.0.0.0".into(),
            port: 7331,
            auth_token: None,
            remote_mode: true,
            pwa_enabled: false,
            telegram_enabled: false,
            vk_enabled: false,
            bitrix_enabled: false,
            meet_enabled: false,
            tracker_enabled: false,
            sites_enabled: false,
        };
        let token = finalize_token_at(&eff, &path).expect("token generated");
        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));

        // Файл должен быть создан и содержать тот же токен.
        let loaded = load_from(&path).unwrap().expect("file written");
        assert_eq!(loaded.auth_token.as_deref(), Some(token.as_str()));
        assert_eq!(loaded.bind.as_deref(), Some("0.0.0.0"));
        assert_eq!(loaded.port, Some(7331));
    }

    #[test]
    fn finalize_token_autogen_merges_existing_file() {
        let dir = tempdir("finalize-merge");
        let path = dir.join("server_config.json");
        // Pre-write file БЕЗ токена, но с port = 9999.
        let pre = ServerConfig {
            auth_token: None,
            bind: Some("0.0.0.0".into()),
            port: Some(9999),
            ..Default::default()
        };
        save_to(&path, &pre).unwrap();

        let eff = EffectiveConfig {
            bind: "0.0.0.0".into(),
            port: 7331,
            auth_token: None,
            remote_mode: true,
            pwa_enabled: false,
            telegram_enabled: false,
            vk_enabled: false,
            bitrix_enabled: false,
            meet_enabled: false,
            tracker_enabled: false,
            sites_enabled: false,
        };
        let token = finalize_token_at(&eff, &path).expect("token generated");

        let loaded = load_from(&path).unwrap().expect("file persists");
        assert_eq!(loaded.auth_token.as_deref(), Some(token.as_str()));
        // Существующий port (9999) сохраняется при merge.
        assert_eq!(loaded.port, Some(9999));
    }

    // Phase 7 — sanity-тесты для is_localhost_bind, используемого в
    // print_public_bind_warning. На localhost-bind warning должен быть no-op,
    // на любом другом — печатать сообщение. Тут проверяем только классификатор
    // (печать в stdout не тестируем — IO-эффекты бесполезно проверять).
    #[test]
    fn is_localhost_bind_recognises_loopback() {
        assert!(is_localhost_bind("127.0.0.1"));
        assert!(is_localhost_bind("127.1.2.3"));
        assert!(is_localhost_bind("::1"));
        assert!(is_localhost_bind("localhost"));
    }

    #[test]
    fn is_localhost_bind_rejects_public() {
        assert!(!is_localhost_bind("0.0.0.0"));
        assert!(!is_localhost_bind("192.168.1.10"));
        assert!(!is_localhost_bind("10.0.0.1"));
        assert!(!is_localhost_bind("203.0.113.42"));
    }

    // Phase 7 — print_public_bind_warning сам по себе печатает в stdout
    // (макрос println!), что неудобно тестировать. Но мы можем по крайней
    // мере проверить guard: на localhost-bind функция должна быть НИКОГДА
    // не вызывать `println!` мимо unit-теста — для этого выделили
    // is_localhost_bind в отдельную функцию (см. выше).
    //
    // Дополнительная проверка: функция не должна паниковать при пустом
    // token / коротком token / unicode-bind.
    #[test]
    fn print_public_bind_warning_no_panic_corner_cases() {
        print_public_bind_warning("127.0.0.1", 8787, Some("anything"), false);
        print_public_bind_warning("0.0.0.0", 8787, None, false);
        print_public_bind_warning("0.0.0.0", 8787, Some(""), false);
        print_public_bind_warning("0.0.0.0", 8787, Some("short"), false);
        print_public_bind_warning("[::]", 8787, Some("abcdef0123456789"), false);
        // PWA-ветка (--pwa) — печатает доп. строку про HTTPS для web push.
        print_public_bind_warning("0.0.0.0", 8787, Some("abcdef0123456789"), true);
        print_public_bind_warning("127.0.0.1", 8787, Some("anything"), true);
    }

    // =========================================================================
    // Phase 8 .6 — server_config invalid JSON + IPv6 + bind conflicts
    // =========================================================================

    #[test]
    fn load_invalid_json_returns_err_with_path_in_message() {
        let dir = tempdir("invalid-json");
        let path = dir.join("server_config.json");
        std::fs::write(&path, b"{ this is not json :(").unwrap();
        let r = load_from(&path);
        let err = r.expect_err("invalid JSON must Err");
        let msg = format!("{err:#}");
        assert!(
            msg.contains(&path.display().to_string()),
            "error должен содержать путь, got: {msg}"
        );
    }

    #[test]
    fn load_empty_file_returns_err() {
        let dir = tempdir("empty-file");
        let path = dir.join("server_config.json");
        std::fs::write(&path, b"").unwrap();
        let r = load_from(&path);
        // 0-байтный файл — невалидный JSON (нужен хотя бы `{}`).
        assert!(r.is_err(), "0-byte файл должен Err");
    }

    #[test]
    fn load_empty_object_is_default() {
        let dir = tempdir("empty-object");
        let path = dir.join("server_config.json");
        std::fs::write(&path, b"{}").unwrap();
        let cfg = load_from(&path).unwrap().expect("loaded");
        assert!(cfg.auth_token.is_none());
        assert!(cfg.bind.is_none());
        assert!(cfg.port.is_none());
    }

    #[test]
    fn load_json_with_unknown_fields_ignored() {
        // serde без deny_unknown_fields — лишние поля игнорируются.
        let dir = tempdir("extra-fields");
        let path = dir.join("server_config.json");
        std::fs::write(
            &path,
            br#"{"auth_token":"x","bind":"0.0.0.0","port":7000,"future_field":42}"#,
        )
        .unwrap();
        let cfg = load_from(&path).unwrap().expect("parses with extras");
        assert_eq!(cfg.auth_token.as_deref(), Some("x"));
        assert_eq!(cfg.port, Some(7000));
    }

    #[cfg(unix)]
    #[test]
    fn save_to_readonly_dir_returns_err_not_panic() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir("readonly");
        // Делаем директорию read-only — write tmp-файла должен упасть.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();

        let path = dir.join("server_config.json");
        let cfg = ServerConfig {
            auth_token: Some("x".into()),
            bind: Some("0.0.0.0".into()),
            port: Some(7331),
            ..Default::default()
        };
        let r = save_to(&path, &cfg);

        // Восстанавливаем permissions для cleanup.
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));

        assert!(r.is_err(), "save_to read-only dir must Err");
        // Сообщение должно упомянуть .tmp путь.
        let msg = format!("{:#}", r.unwrap_err());
        assert!(
            msg.contains("failed to write tmp") || msg.contains("Permission"),
            "ожидаем informative message, got: {msg}"
        );
    }

    // IPv6 классификация
    //
    // Текущий is_localhost_bind покрывает только строки "::1", "127.x", "localhost".
    // Фактическое поведение для bracketed-форм и unspecified address — закрепляем
    // тестами-as-spec.

    #[test]
    fn is_localhost_bind_ipv6_unbracketed_loopback() {
        assert!(is_localhost_bind("::1"));
    }

    #[test]
    fn is_localhost_bind_ipv6_bracketed_loopback_not_recognized() {
        // [::1] не классифицируется как loopback (только "::1").
        // Тест-as-spec для текущего поведения. Если потребуется — добавить
        // обработку bracket-формы в is_localhost_bind.
        assert!(
            !is_localhost_bind("[::1]"),
            "bracket-форма не распознаётся текущей реализацией"
        );
    }

    #[test]
    fn is_localhost_bind_ipv6_link_local_is_public() {
        // fe80::1 — link-local, НЕ loopback. is_localhost_bind должен вернуть false.
        assert!(!is_localhost_bind("fe80::1"));
    }

    #[test]
    fn is_localhost_bind_ipv6_unspecified_is_public() {
        // :: — any/unspecified IPv6 address. Аналог 0.0.0.0 для v6.
        assert!(!is_localhost_bind("::"));
    }

    #[test]
    fn resolve_legacy_bind_overrides_to_127001_even_with_cli_bind() {
        // Конфликт: --bind 0.0.0.0 БЕЗ --remote → resolve должен принудительно
        // понизить до 127.0.0.1 (defense-in-depth от случайного публичного bind'а).
        let cli = RunOptions {
            remote: false,
            bind: Some("0.0.0.0".to_string()),
            ..Default::default()
        };
        let eff = resolve(&cli, None);
        assert!(!eff.remote_mode);
        assert_eq!(
            eff.bind, "127.0.0.1",
            "legacy mode принудительно понижает bind до loopback"
        );
    }

    // =========================================================================
    // PWA-резолюция — матрица приоритетов CLI > file > env(DEVFORGE_PWA) >
    // default(false). НЕ дублирует существующие resolve_pwa_* тесты.
    //
    // ВНИМАНИЕ ПРО ENV: DEVFORGE_PWA — process-global. cargo гоняет тесты
    // параллельно в потоках одного процесса, поэтому set_var/remove_var
    // НЕБЕЗОПАСНЫ при параллелизме. ВСЕ env-зависимые проверки собраны в один
    // последовательный тест `pwa_env_matrix` с гарантированным восстановлением
    // env в конце. Не-env тесты используют guard `if env::var(ENV_PWA).is_err()`.
    // =========================================================================

    /// CLI --pwa перебивает file pwa:false (CLI — старший приоритет).
    /// Env-независимо: CLI true даёт true до любого обращения к env.
    #[test]
    fn resolve_pwa_cli_true_overrides_file_false() {
        let cli = RunOptions {
            pwa: true,
            ..Default::default()
        };
        let file = ServerConfig {
            pwa: Some(false),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.pwa_enabled, "CLI true перебивает file false");
    }

    /// pwa_enabled ортогонален remote_mode (CLI true → true и при remote=false,
    /// и при remote=true). Env-независимо (CLI true короткозамыкает.).
    #[test]
    fn resolve_pwa_orthogonal_to_remote_mode() {
        let local = resolve(
            &RunOptions {
                pwa: true,
                remote: false,
                ..Default::default()
            },
            None,
        );
        let remote = resolve(
            &RunOptions {
                pwa: true,
                remote: true,
                ..Default::default()
            },
            None,
        );
        assert!(local.pwa_enabled);
        assert!(remote.pwa_enabled);
    }

    /// CLI true побеждает любую комбинацию нижних источников (env=0 + file:false).
    #[test]
    fn resolve_pwa_cli_true_beats_env0_and_file_false() {
        // CLI true короткозамыкает `||` до обращения к env, поэтому тест
        // детерминирован независимо от внешнего DEVFORGE_PWA.
        let cli = RunOptions {
            pwa: true,
            ..Default::default()
        };
        let file = ServerConfig {
            pwa: Some(false),
            ..Default::default()
        };
        let eff = resolve(&cli, Some(&file));
        assert!(eff.pwa_enabled);
    }

    /// resolve остаётся pure: не пишет на диск и не генерит токен при
    /// вычислении pwa_enabled. Проверяем отсутствие side-effects через файл,
    /// которого resolve не должен создавать (он не принимает путь вовсе).
    #[test]
    fn resolve_pwa_is_pure_no_side_effects() {
        let cli = RunOptions {
            pwa: true,
            ..Default::default()
        };
        // resolve не принимает путь и физически не может писать на диск —
        // тест-as-spec фиксирует, что гейтинг фич (VAPID/роуты) делает main.rs,
        // а не resolve. Просто проверяем результат без падений.
        let eff = resolve(&cli, None);
        assert!(eff.pwa_enabled);
        assert!(eff.auth_token.is_none(), "resolve токен не генерит");
    }

    /// Расширенная truthy-матрица env_flag_is_truthy: регистр, пробелы, мусор.
    /// Дополняет существующий env_flag_is_truthy_matrix граничными формами.
    #[test]
    fn env_flag_is_truthy_extended_matrix() {
        // truthy
        for v in ["1", "true", "TRUE", "Yes", " on ", "On", "YES", "tRuE"] {
            assert!(env_flag_is_truthy(v), "ожидался truthy: {v:?}");
        }
        // falsy — мусор, отрицания, частичные совпадения
        for v in [
            "0", "false", "", "nope", "2", "enable", "o n", "truee", "1 0", " ",
            "yess", "onn", "disable",
        ] {
            assert!(!env_flag_is_truthy(v), "ожидался falsy: {v:?}");
        }
    }

    /// Единственный env-мутирующий тест: вся матрица DEVFORGE_PWA в одном
    /// последовательном #[test] (нет внутреннего параллелизма). Env
    /// восстанавливается в конце.
    ///
    /// Покрывает edge_cases:
    ///   - env=1 включает без CLI и file
    ///   - env truthy побеждает file pwa:false (логическое ИЛИ, нет veto)
    ///   - мусорный env не включает (спуск к default false)
    ///   - default false когда env снят и нет других источников
    ///   - file pwa:false + env снят → off
    #[test]
    fn pwa_env_matrix() {
        let saved = std::env::var(ENV_PWA).ok();

        // env=1, нет CLI/file → включено (env, третий приоритет).
        std::env::set_var(ENV_PWA, "1");
        assert!(resolve(&RunOptions::default(), None).pwa_enabled, "env=1 включает");
        // file.pwa=None не блокирует env.
        let file_none = ServerConfig { pwa: None, ..Default::default() };
        assert!(
            resolve(&RunOptions::default(), Some(&file_none)).pwa_enabled,
            "file None не блокирует env"
        );

        // ИНВАРИАНТ OR: env truthy побеждает даже при file pwa:false (нет veto).
        std::env::set_var(ENV_PWA, "true");
        let file_false = ServerConfig { pwa: Some(false), ..Default::default() };
        assert!(
            resolve(&RunOptions::default(), Some(&file_false)).pwa_enabled,
            "truthy env включает несмотря на file:false (резолюция = ИЛИ, не first-wins)"
        );

        // Мусорный env → не включает (спуск к default false).
        for junk in ["nope", "0", "false", "", "2", "enable"] {
            std::env::set_var(ENV_PWA, junk);
            assert!(
                !resolve(&RunOptions::default(), None).pwa_enabled,
                "мусорный env {junk:?} не включает PWA"
            );
        }

        // CLI true при env=0 и file:false → всё равно true (CLI старший).
        std::env::set_var(ENV_PWA, "0");
        let cli_pwa = RunOptions { pwa: true, ..Default::default() };
        assert!(
            resolve(&cli_pwa, Some(&file_false)).pwa_enabled,
            "CLI true побеждает env=0 и file:false"
        );

        // env снят: default false без источников; file:false тоже off.
        std::env::remove_var(ENV_PWA);
        assert!(
            !resolve(&RunOptions::default(), None).pwa_enabled,
            "без CLI/file/env → default false"
        );
        assert!(
            !resolve(&RunOptions::default(), Some(&file_false)).pwa_enabled,
            "file:false + env снят → off"
        );
        // file:true достаточно без env.
        let file_true = ServerConfig { pwa: Some(true), ..Default::default() };
        assert!(
            resolve(&RunOptions::default(), Some(&file_true)).pwa_enabled,
            "file:true включает без env"
        );

        // Восстановить env.
        match saved {
            Some(v) => std::env::set_var(ENV_PWA, v),
            None => std::env::remove_var(ENV_PWA),
        }
    }

    // -------------------------------------------------------------------------
    // print_public_bind_warning — расширение веток (pwa_enabled true/false ×
    // localhost/public × битый токен). Печать в stdout не ассертим — проверяем
    // отсутствие паники и корректность guard'ов (is_localhost_bind).
    // -------------------------------------------------------------------------

    /// PWA web-push строка печатается только при public bind + pwa_enabled
    /// (no-panic на public+pwa). Также: localhost+pwa → ранний return (no-op);
    /// public + pwa выкл → без pwa-блока.
    #[test]
    fn print_public_bind_warning_pwa_branches_no_panic() {
        // public + pwa → печатает web-push строку.
        print_public_bind_warning("0.0.0.0", 8787, Some("abcdef0123456789"), true);
        // localhost + pwa → ранний return по is_localhost_bind, ничего не печатает.
        print_public_bind_warning("127.0.0.1", 8787, Some("anything"), true);
        print_public_bind_warning("::1", 8787, Some("anything"), true);
        print_public_bind_warning("localhost", 8787, Some("anything"), true);
        // public + pwa выкл → обычный warning без pwa-блока.
        print_public_bind_warning("0.0.0.0", 8787, Some("abcdef0123456789"), false);
    }

    /// no-panic на битом/пустом/коротком токене + bracket/unicode bind при
    /// pwa_enabled=true (срез &t[..8]/&t[len-4..] защищён len>=8).
    #[test]
    fn print_public_bind_warning_corner_tokens_with_pwa() {
        print_public_bind_warning("0.0.0.0", 8787, None, true);
        print_public_bind_warning("0.0.0.0", 8787, Some(""), true);
        print_public_bind_warning("0.0.0.0", 8787, Some("short"), true);
        print_public_bind_warning("[::]", 8787, Some("abcdef0123456789"), true);
        print_public_bind_warning("192.168.1.5", 65535, Some("7"), true);
        // ровно 8 символов — граница len>=8.
        print_public_bind_warning("0.0.0.0", 1, Some("12345678"), true);
    }
}

#[cfg(test)]
mod sites_config_tests {
    use super::*;
    #[test]
    fn sites_can_be_enabled_independently_from_cli_file_or_environment(){
        let no_env=|_:&str|None;
        assert!(!resolve_with_env(&RunOptions::default(),None,&no_env).sites_enabled);
        assert!(resolve_with_env(&RunOptions{sites:true,..Default::default()},None,&no_env).sites_enabled);
        assert!(resolve_with_env(&RunOptions::default(),Some(&ServerConfig{sites:Some(true),..Default::default()}),&no_env).sites_enabled);
        let env=|key:&str|(key==ENV_SITES).then(||"1".into());
        let effective=resolve_with_env(&RunOptions::default(),None,&env);
        assert!(effective.sites_enabled);
        assert!(!effective.meet_enabled&&!effective.tracker_enabled&&!effective.telegram_enabled);
    }
}
