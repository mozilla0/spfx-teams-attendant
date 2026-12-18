//! Konfiguration aus Umgebungsvariablen (.env auf dem Server).

use chrono::DateTime;
use chrono_tz::Tz;

use crate::calls::Target;
use crate::hours::Hours;

pub struct Config {
    pub listen: String,
    pub tenant_id: String,
    pub client_id: String,
    pub cert_file: String,
    /// öffentliche Adresse des Bots (Benachrichtigungen und Ansagen), ohne / am Ende
    pub public_url: String,
    /// erlaubte Herkunft der Konsole (SharePoint-Adresse des Tenants)
    pub cors_origins: Vec<String>,
    pub queue_name: String,
    pub hours: Hours,
    pub tz: Tz,
    pub overflow_seconds: u64,
    pub overflow_target: Option<Target>,
    pub closed_target: Option<Target>,
    pub hold_music: String,
    pub prompt_dir: String,
    /// beschreibbares Datenverzeichnis (Einstellungen, eigene Ansagen)
    pub data_dir: String,
    pub language: String,
    pub region: String,
}

fn var(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn target(name: &str) -> Result<Option<Target>, String> {
    let v = var(name, "");
    if v.is_empty() {
        return Ok(None);
    }
    Target::parse(&v)
        .map(Some)
        .map_err(|e| format!("{name}: {e}"))
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        if std::env::var("ENTRA_CLIENT_SECRET").is_ok() || std::env::var("CLIENT_SECRET").is_ok() {
            return Err(
                "Ein Client-Secret ist nicht erlaubt. Der Bot meldet sich nur mit Zertifikat an (siehe README)."
                    .into(),
            );
        }
        let public_url = var("PUBLIC_URL", "").trim_end_matches('/').to_string();
        if !public_url.starts_with("https://") {
            return Err(
                "PUBLIC_URL muss mit https:// beginnen (Microsoft ruft den Bot darüber auf)".into(),
            );
        }
        let cors_origins: Vec<String> = var("CORS_ORIGINS", "")
            .split(',')
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        for o in &cors_origins {
            if !o.starts_with("https://") || o.contains('*') {
                return Err(format!(
                    "CORS_ORIGINS: «{o}» muss eine https-Adresse ohne * sein"
                ));
            }
        }
        let hours =
            Hours::parse(&var("OPENING_HOURS", "")).map_err(|e| format!("OPENING_HOURS: {e}"))?;
        let tz: Tz = var("TIMEZONE", "Europe/Zurich")
            .parse()
            .map_err(|_| "TIMEZONE: unbekannte Zeitzone".to_string())?;
        let overflow_seconds: u64 = var("OVERFLOW_SECONDS", "60")
            .parse()
            .map_err(|_| "OVERFLOW_SECONDS muss eine Zahl sein".to_string())?;
        if !(15..=3600).contains(&overflow_seconds) {
            return Err("OVERFLOW_SECONDS muss zwischen 15 und 3600 liegen".into());
        }
        let hold_music = match var("HOLD_MUSIC", "klavier").as_str() {
            "klavier" => "wartemusik-klavier",
            "arpeggio" => "wartemusik-arpeggio",
            "eigene" => "wartemusik-eigene",
            other => {
                return Err(format!(
                    "HOLD_MUSIC: «{other}» unbekannt (klavier, arpeggio, eigene)"
                ))
            }
        }
        .to_string();
        Ok(Self {
            listen: var("LISTEN", "0.0.0.0:8080"),
            tenant_id: var("ENTRA_TENANT_ID", ""),
            client_id: var("ENTRA_CLIENT_ID", ""),
            cert_file: var("ENTRA_CERT_FILE", "/run/secrets/entra_cert"),
            public_url,
            cors_origins,
            queue_name: var("QUEUE_NAME", "Zentrale"),
            hours,
            tz,
            overflow_seconds,
            overflow_target: target("OVERFLOW_TARGET")?,
            closed_target: target("CLOSED_TARGET")?,
            hold_music,
            prompt_dir: var("PROMPT_DIR", "/data/prompts"),
            data_dir: var("DATA_DIR", "/data/state"),
            language: var("LANGUAGE", "de-CH"),
            region: var("REGION", "CH"),
        })
    }

    pub fn local_now(&self) -> DateTime<Tz> {
        chrono::Utc::now().with_timezone(&self.tz)
    }
}
