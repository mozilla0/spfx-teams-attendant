//! Telefonie-Bot der Vermittlungskonsole.
//!
//! - `POST /calling`: Benachrichtigungen der Calling-Plattform (Token wird geprüft)
//! - `GET /prompts/{name}.wav`: Ansagen und Wartemusik (Microsoft lädt sie von hier)
//! - `/api/…`: Schnittstelle für die Konsole (Zugriffstoken mit MFA und Rolle Vermittlung.Operator)

mod audio;
mod callbacks;
mod calls;
mod config;
mod entra;
mod fault;
mod history;
mod hours;
mod settings;
mod version;

use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::{AllowOrigin, CorsLayer};

use calls::{Hub, Target};
use config::Config;
use entra::{Entra, Operator};
use fault::Fault;

#[derive(Clone)]
struct AppState {
    cfg: Arc<Config>,
    entra: Arc<Entra>,
    hub: Arc<Hub>,
}

/// Eingebaute Ansagen; eigene Dateien im PROMPT_DIR haben Vorrang.
macro_rules! prompts {
    ($($n:literal),* $(,)?) => {
        &[$(($n, include_bytes!(concat!("../prompts/", $n, ".wav")))),*]
    };
}

const PROMPTS: &[(&str, &[u8])] = prompts!(
    "begruessung",
    "begruessung-fr",
    "begruessung-it",
    "begruessung-en",
    "geschlossen",
    "geschlossen-fr",
    "geschlossen-it",
    "geschlossen-en",
    "combox",
    "combox-fr",
    "combox-it",
    "combox-en",
    "weiterleitung",
    "weiterleitung-fr",
    "weiterleitung-it",
    "weiterleitung-en",
    "menu-de-1",
    "menu-de-2",
    "menu-de-3",
    "menu-de-4",
    "menu-fr-1",
    "menu-fr-2",
    "menu-fr-3",
    "menu-fr-4",
    "menu-it-1",
    "menu-it-2",
    "menu-it-3",
    "menu-it-4",
    "menu-en-1",
    "menu-en-2",
    "menu-en-3",
    "menu-en-4",
    "wartemusik-klavier",
    "wartemusik-arpeggio",
);

fn err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

/// Fehler mit Code; die Konsole übersetzt ihn, `error` ist die deutsche Meldung.
fn fault(status: StatusCode, f: &Fault) -> Response {
    (
        status,
        Json(json!({ "error": f.german(), "code": f.code, "args": f.args })),
    )
        .into_response()
}

fn auth_header(h: &HeaderMap) -> Option<&str> {
    h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
}

async fn operator(st: &AppState, h: &HeaderMap) -> Result<Operator, Response> {
    st.entra.verify_operator(auth_header(h)).await.map_err(|e| {
        tracing::info!("Zugriff verweigert: {e}");
        fault(StatusCode::UNAUTHORIZED, &e)
    })
}

async fn health(State(st): State<AppState>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": version::VERSION,
        "commit": version::COMMIT,
        "certificate": {
            "subject": st.entra.cert.subject,
            "sha1": st.entra.cert.sha1,
            "days_left": st.entra.cert.days_left(),
        }
    }))
}

async fn version_info() -> Json<Value> {
    Json(version::info())
}

async fn calling(State(st): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(e) = st.entra.verify_callback(auth_header(&headers)).await {
        tracing::warn!("Benachrichtigung abgelehnt: {e}");
        return err(StatusCode::UNAUTHORIZED, "Token ungültig");
    }
    let Ok(v) = serde_json::from_slice::<Value>(&body) else {
        return err(StatusCode::BAD_REQUEST, "Ungültiges JSON");
    };
    // Rasch quittieren, Verarbeitung im Hintergrund
    let hub = st.hub.clone();
    tokio::spawn(async move { hub.notify(v).await });
    StatusCode::ACCEPTED.into_response()
}

/// Ansage suchen: in der Konsole hochgeladen, dann PROMPT_DIR, dann eingebaut.
/// Eigene Ansagen gelten je Sprache (begruessung = Deutsch, begruessung-fr = Französisch …).
async fn prompt_bytes(cfg: &Config, name: &str) -> Option<Vec<u8>> {
    let uploaded = std::path::Path::new(&cfg.data_dir)
        .join("prompts")
        .join(format!("{name}.wav"));
    if let Ok(b) = tokio::fs::read(&uploaded).await {
        return Some(b);
    }
    let own = std::path::Path::new(&cfg.prompt_dir).join(format!("{name}.wav"));
    if let Ok(b) = tokio::fs::read(&own).await {
        return Some(b);
    }
    PROMPTS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, b)| b.to_vec())
}

fn uploaded_path(cfg: &Config, p: audio::Prompt, lang: &str) -> std::path::PathBuf {
    std::path::Path::new(&cfg.data_dir)
        .join("prompts")
        .join(format!("{}.wav", p.file_stem(lang)))
}

#[derive(Deserialize)]
struct LangQuery {
    lang: Option<String>,
}

/// Sprache aus ?lang=…, unbekannt → Deutsch
fn lang_of(q: &LangQuery) -> String {
    let l = q.lang.as_deref().unwrap_or("de");
    if settings::LANGUAGES.contains(&l) {
        l.to_string()
    } else {
        "de".into()
    }
}

/// Darf der Vermittler dieses Gespräch bedienen? (Warteschlange sichtbar)
async fn guard_call(st: &AppState, op: &Operator, id: &str) -> Result<(), Response> {
    let Some(queue) = st.hub.queue_of(id).await else {
        return Err(fault(StatusCode::CONFLICT, &Fault::new("call.gone")));
    };
    if st.hub.access(&op.oid, op.admin).await.sees(&queue) {
        Ok(())
    } else {
        tracing::info!("{}: kein Zugriff auf Warteschlange {queue}", op.upn);
        Err(fault(StatusCode::FORBIDDEN, &Fault::new("call.forbidden")))
    }
}

/// Darf der Vermittler diesen Rückruf sehen?
async fn guard_callback(st: &AppState, op: &Operator, id: &str) -> Result<(), Response> {
    let Some(cb) = st.hub.callbacks.get(id).await else {
        return Err(fault(StatusCode::NOT_FOUND, &Fault::new("callback.gone")));
    };
    if st.hub.access(&op.oid, op.admin).await.sees(&cb.queue) {
        Ok(())
    } else {
        Err(fault(StatusCode::FORBIDDEN, &Fault::new("call.forbidden")))
    }
}

async fn admin(st: &AppState, h: &HeaderMap) -> Result<Operator, Response> {
    let op = operator(st, h).await?;
    if !op.admin {
        return Err(fault(StatusCode::FORBIDDEN, &Fault::new("auth.admin")));
    }
    Ok(op)
}

/// Ansagen je Sprache (Wartemusik einmal, mit Sprache «»)
async fn prompt_info(cfg: &Config) -> Value {
    let mut list = Vec::new();
    for p in audio::PROMPTS {
        let langs: Vec<&str> = if p.spoken() {
            settings::LANGUAGES.to_vec()
        } else {
            vec![""]
        };
        for lang in langs {
            let custom = tokio::fs::metadata(uploaded_path(cfg, p, lang))
                .await
                .is_ok();
            let seconds = prompt_bytes(cfg, &p.file_stem(lang))
                .await
                .and_then(|b| audio::wav_seconds(&b));
            list.push(json!({
                "key": p.key(),
                "lang": lang,
                "custom": custom,
                "seconds": seconds,
            }));
        }
    }
    json!(list)
}

async fn admin_get_settings(State(st): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(r) = admin(&st, &headers).await {
        return r;
    }
    let a = st.hub.active();
    Json(json!({
        "settings": a.settings,
        "prompts": prompt_info(&st.cfg).await,
        "timezone": st.cfg.tz.name(),
        "entries": st.hub.seen_entries().await,
    }))
    .into_response()
}

async fn admin_save_settings(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(s): Json<settings::Settings>,
) -> Response {
    let op = match admin(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let active = match s.activate() {
        Ok(a) => a,
        Err(e) => return fault(StatusCode::BAD_REQUEST, &e),
    };
    if let Err(e) = settings::save(&st.cfg.data_dir, &active.settings).await {
        tracing::warn!("{e}");
        return fault(
            StatusCode::INTERNAL_SERVER_ERROR,
            &Fault::with("settings.save", &[&e]),
        );
    }
    tracing::info!("Einstellungen geändert durch {}", op.upn);
    st.hub.set_active(active);
    st.hub.forget_members().await;
    StatusCode::NO_CONTENT.into_response()
}

async fn admin_get_prompt(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(key): Path<String>,
    Query(q): Query<LangQuery>,
) -> Response {
    if let Err(r) = admin(&st, &headers).await {
        return r;
    }
    let Some(p) = audio::Prompt::parse(&key) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match prompt_bytes(&st.cfg, &p.file_stem(&lang_of(&q))).await {
        Some(b) => ([(header::CONTENT_TYPE, "audio/wav")], b).into_response(),
        None => fault(StatusCode::NOT_FOUND, &Fault::new("audio.missing")),
    }
}

async fn admin_upload_prompt(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(key): Path<String>,
    Query(q): Query<LangQuery>,
    body: Bytes,
) -> Response {
    let op = match admin(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let Some(p) = audio::Prompt::parse(&key) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let data = body.to_vec();
    let wav = match tokio::task::spawn_blocking(move || audio::convert(&data, p)).await {
        Ok(Ok(w)) => w,
        Ok(Err(e)) => return fault(StatusCode::BAD_REQUEST, &e),
        Err(_) => {
            return fault(
                StatusCode::INTERNAL_SERVER_ERROR,
                &Fault::new("audio.aborted"),
            )
        }
    };
    let lang = lang_of(&q);
    if let Err(e) = audio::store(&uploaded_path(&st.cfg, p, &lang), &wav).await {
        tracing::warn!("Ansage nicht speicherbar: {e}");
        return fault(
            StatusCode::INTERNAL_SERVER_ERROR,
            &Fault::with("audio.store", &[&e]),
        );
    }
    tracing::info!("Ansage {} ({lang}) hochgeladen durch {}", p.key(), op.upn);
    Json(prompt_info(&st.cfg).await).into_response()
}

async fn admin_delete_prompt(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(key): Path<String>,
    Query(q): Query<LangQuery>,
) -> Response {
    let op = match admin(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let Some(p) = audio::Prompt::parse(&key) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let lang = lang_of(&q);
    let _ = tokio::fs::remove_file(uploaded_path(&st.cfg, p, &lang)).await;
    tracing::info!("Ansage {} ({lang}) gelöscht durch {}", p.key(), op.upn);
    Json(prompt_info(&st.cfg).await).into_response()
}

async fn prompt(State(st): State<AppState>, Path(file): Path<String>) -> Response {
    let Some(name) = file.strip_suffix(".wav") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(bytes) = prompt_bytes(&st.cfg, name).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, "audio/wav"),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        bytes,
    )
        .into_response()
}

async fn api_state(State(st): State<AppState>, headers: HeaderMap) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let access = st.hub.access(&op.oid, op.admin).await;
    let mut snap = st.hub.snapshot(&access).await;
    snap["me"] = json!(op);
    snap["version"] = json!(version::VERSION);
    Json(snap).into_response()
}

async fn api_pickup(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if let Err(r) = guard_call(&st, &op, &id).await {
        return r;
    }
    tracing::info!("{} übernimmt {id}", op.upn);
    match st.hub.pickup(&id, &op.oid, &op.name).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => fault(StatusCode::CONFLICT, &e),
    }
}

#[derive(Deserialize)]
struct TransferReq {
    target: String,
    label: Option<String>,
}

async fn api_transfer(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<TransferReq>,
) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if let Err(r) = guard_call(&st, &op, &id).await {
        return r;
    }
    let target = match Target::parse(&req.target) {
        Ok(t) => t,
        Err(e) => return fault(StatusCode::BAD_REQUEST, &e),
    };
    let label: String = req
        .label
        .unwrap_or_else(|| req.target.clone())
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    tracing::info!("{} leitet {id} weiter an {label}", op.upn);
    match st.hub.forward(&id, target, &label).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => fault(StatusCode::CONFLICT, &e),
    }
}

async fn api_hangup(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if let Err(r) = guard_call(&st, &op, &id).await {
        return r;
    }
    tracing::info!("{} beendet {id}", op.upn);
    match st.hub.hangup(&id).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => fault(StatusCode::CONFLICT, &e),
    }
}

/// Wartenden Anrufer in die Combox schicken
async fn api_voicemail(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if let Err(r) = guard_call(&st, &op, &id).await {
        return r;
    }
    tracing::info!("{} schickt {id} in die Combox", op.upn);
    match st.hub.to_voicemail(&id).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => fault(StatusCode::CONFLICT, &e),
    }
}

/// Rückruf als erledigt markieren
async fn api_callback_done(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if let Err(r) = guard_callback(&st, &op, &id).await {
        return r;
    }
    if st.hub.callbacks.done(&id, &op.upn).await {
        tracing::info!("Rückruf {id} erledigt durch {}", op.upn);
        StatusCode::NO_CONTENT.into_response()
    } else {
        fault(StatusCode::NOT_FOUND, &Fault::new("callback.gone"))
    }
}

/// Nachricht aus der Combox anhören
async fn api_callback_audio(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let op = match operator(&st, &headers).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if let Err(r) = guard_callback(&st, &op, &id).await {
        return r;
    }
    let known = st.hub.callbacks.get(&id).await;
    let Some(path) = known.and_then(|_| st.hub.callbacks.audio_path(&id)) else {
        return fault(StatusCode::NOT_FOUND, &Fault::new("callback.gone"));
    };
    match tokio::fs::read(&path).await {
        Ok(b) => {
            tracing::info!("Nachricht {id} angehört durch {}", op.upn);
            let kind = if b.starts_with(b"OggS") {
                "audio/ogg"
            } else {
                "audio/wav"
            };
            (
                [
                    (header::CONTENT_TYPE, kind),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                b,
            )
                .into_response()
        }
        Err(_) => fault(StatusCode::NOT_FOUND, &Fault::new("audio.missing")),
    }
}

async fn security_headers(req: axum::extract::Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert(
        "strict-transport-security",
        HeaderValue::from_static("max-age=31536000"),
    );
    h.insert(
        "content-security-policy",
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
    );
    res
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "attendant_bot=info".into()),
        )
        .init();

    if std::env::args().nth(1).as_deref() == Some("version") {
        println!("{} ({})", version::VERSION, version::COMMIT);
        return;
    }

    let cfg = match Config::from_env() {
        Ok(c) => Arc::new(c),
        Err(e) => {
            eprintln!("Konfiguration ungültig: {e}");
            std::process::exit(2);
        }
    };
    let pem = match std::fs::read_to_string(&cfg.cert_file) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Zertifikat {} nicht lesbar: {e}", cfg.cert_file);
            std::process::exit(2);
        }
    };
    let entra = match Entra::new(cfg.tenant_id.clone(), cfg.client_id.clone(), &pem) {
        Ok(e) => Arc::new(e),
        Err(e) => {
            eprintln!("Entra-Konfiguration ungültig: {e}");
            std::process::exit(2);
        }
    };
    let days = entra.cert.days_left();
    if days < 30 {
        tracing::warn!("Zertifikat läuft in {days} Tagen ab – rechtzeitig erneuern (README)");
    }

    let active = settings::load(&cfg);
    let hub = Hub::new(cfg.clone(), entra.clone(), active);
    calls::spawn_ticker(hub.clone());
    {
        // tägliche Warnung bei bald ablaufendem Zertifikat
        let entra = entra.clone();
        tokio::spawn(async move {
            let mut iv = tokio::time::interval(std::time::Duration::from_secs(86_400));
            loop {
                iv.tick().await;
                let d = entra.cert.days_left();
                if d < 30 {
                    tracing::warn!("Zertifikat läuft in {d} Tagen ab");
                }
            }
        });
    }

    let origins: Vec<HeaderValue> = cfg
        .cors_origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
        .max_age(std::time::Duration::from_secs(600));

    let st = AppState {
        cfg: cfg.clone(),
        entra,
        hub,
    };
    let api = Router::new()
        .route("/api/state", get(api_state))
        .route("/api/calls/{id}/pickup", post(api_pickup))
        .route("/api/calls/{id}/transfer", post(api_transfer))
        .route("/api/calls/{id}/hangup", post(api_hangup))
        .route("/api/calls/{id}/voicemail", post(api_voicemail))
        .route("/api/callbacks/{id}/done", post(api_callback_done))
        .route("/api/callbacks/{id}/audio", get(api_callback_audio))
        .route(
            "/api/admin/settings",
            get(admin_get_settings).post(admin_save_settings),
        )
        .route(
            "/api/admin/prompts/{key}",
            get(admin_get_prompt)
                .post(admin_upload_prompt)
                .delete(admin_delete_prompt)
                .layer(axum::extract::DefaultBodyLimit::max(
                    audio::MAX_UPLOAD + 1024,
                )),
        )
        .layer(cors);
    let app = Router::new()
        .route("/health", get(health))
        .route("/version", get(version_info))
        .route("/calling", post(calling))
        .route("/prompts/{file}", get(prompt))
        .merge(api)
        .layer(middleware::from_fn(security_headers))
        .layer(axum::extract::DefaultBodyLimit::max(1024 * 1024))
        .with_state(st);

    let listener = tokio::net::TcpListener::bind(&cfg.listen)
        .await
        .unwrap_or_else(|e| panic!("{} nicht verfügbar: {e}", cfg.listen));
    tracing::info!(
        "Vermittlungs-Bot {} hört auf {}",
        version::VERSION,
        cfg.listen
    );
    axum::serve(listener, app).await.expect("Server");
}
