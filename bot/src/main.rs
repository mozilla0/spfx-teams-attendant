//! Telefonie-Bot der Vermittlungskonsole.
//!
//! - `POST /calling`: Benachrichtigungen der Calling-Plattform (Token wird geprüft)
//! - `GET /prompts/{name}.wav`: Ansagen und Wartemusik (Microsoft lädt sie von hier)
//! - `/api/…`: Schnittstelle für die Konsole (Zugriffstoken mit MFA und Rolle Vermittlung.Operator)

mod calls;
mod config;
mod entra;
mod hours;
mod version;

use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::{Path, State},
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

#[derive(Clone)]
struct AppState {
    cfg: Arc<Config>,
    entra: Arc<Entra>,
    hub: Arc<Hub>,
}

/// Eingebaute Ansagen; eigene Dateien im PROMPT_DIR haben Vorrang.
const PROMPTS: &[(&str, &[u8])] = &[
    ("begruessung", include_bytes!("../prompts/begruessung.wav")),
    ("geschlossen", include_bytes!("../prompts/geschlossen.wav")),
    (
        "weiterleitung",
        include_bytes!("../prompts/weiterleitung.wav"),
    ),
    (
        "wartemusik-klavier",
        include_bytes!("../prompts/wartemusik-klavier.wav"),
    ),
    (
        "wartemusik-arpeggio",
        include_bytes!("../prompts/wartemusik-arpeggio.wav"),
    ),
];

fn err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn auth_header(h: &HeaderMap) -> Option<&str> {
    h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
}

async fn operator(st: &AppState, h: &HeaderMap) -> Result<Operator, Response> {
    st.entra.verify_operator(auth_header(h)).await.map_err(|e| {
        tracing::info!("Zugriff verweigert: {e}");
        err(StatusCode::UNAUTHORIZED, e)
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

async fn prompt(State(st): State<AppState>, Path(file): Path<String>) -> Response {
    let Some(name) = file.strip_suffix(".wav") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let own = std::path::Path::new(&st.cfg.prompt_dir).join(format!("{name}.wav"));
    let bytes: Vec<u8> = match tokio::fs::read(&own).await {
        Ok(b) => b,
        Err(_) => match PROMPTS.iter().find(|(n, _)| *n == name) {
            Some((_, b)) => b.to_vec(),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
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
    let mut snap = st.hub.snapshot().await;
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
    tracing::info!("{} übernimmt {id}", op.upn);
    match st.hub.pickup(&id, &op.oid, &op.name).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => err(StatusCode::CONFLICT, e),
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
    let target = match Target::parse(&req.target) {
        Ok(t) => t,
        Err(e) => return err(StatusCode::BAD_REQUEST, e),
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
        Err(e) => err(StatusCode::CONFLICT, e),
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
    tracing::info!("{} beendet {id}", op.upn);
    match st.hub.hangup(&id).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => err(StatusCode::CONFLICT, e),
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

    let hub = Hub::new(cfg.clone(), entra.clone());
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
        .allow_methods([Method::GET, Method::POST])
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
