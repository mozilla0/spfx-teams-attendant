//! Warteschlange und Gesprächssteuerung über die Calling-API von Microsoft Graph.
//!
//! Ablauf eines Anrufs auf dem Ressourcenkonto:
//! 1. `incoming` → der Bot nimmt an (Medien bleiben bei Microsoft, service-hosted media).
//! 2. `established` → Begrüssung, danach Wartemusik in Schleife. Der Anruf steht in der Warteschlange.
//! 3. Der Vermittler übernimmt oder leitet weiter: Der Bot übergibt das Gespräch per Transfer
//!    (an einen Teams-Benutzer oder eine Telefonnummer) und ist danach nicht mehr beteiligt.
//! 4. Ausserhalb der Öffnungszeiten: Ansage, danach Weiterleitung an das Ziel oder Auflegen.
//! 5. Wartet ein Anruf länger als die Überlaufzeit, wird er an das Überlaufziel weitergeleitet.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::config::Config;
use crate::entra::{is_guid, Entra};
use crate::fault::Fault;
use crate::settings::Active;

const GRAPH: &str = "https://graph.microsoft.com/v1.0";

/// Ziel einer Weiterleitung
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Teams-Benutzer (Objekt-ID)
    User(String),
    /// Telefonnummer im Format E.164
    Phone(String),
}

impl Target {
    pub fn parse(s: &str) -> Result<Self, Fault> {
        let s = s.trim();
        if is_guid(s) {
            return Ok(Target::User(s.to_lowercase()));
        }
        let compact: String = s
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '/' | '.'))
            .collect();
        let e164 = if let Some(rest) = compact.strip_prefix("00") {
            format!("+{rest}")
        } else {
            compact
        };
        let digits = e164.strip_prefix('+').unwrap_or("");
        if digits.len() >= 6 && digits.len() <= 15 && digits.chars().all(|c| c.is_ascii_digit()) {
            Ok(Target::Phone(e164))
        } else {
            Err(Fault::with("target.invalid", &[&s]))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// angenommen, Verbindung wird aufgebaut
    Incoming,
    /// in der Warteschlange, Wartemusik läuft
    Waiting,
    /// Weiterleitung läuft
    Transferring,
    /// ausserhalb der Öffnungszeiten, Ansage läuft
    Closed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Call {
    pub id: String,
    /// Nummer (E.164) oder leer
    pub number: String,
    /// Anzeigename, falls die Plattform einen liefert (z. B. interner Anrufer)
    pub name: Option<String>,
    pub arrived: i64,
    pub phase: Phase,
    /// wohin gerade weitergeleitet wird
    pub transfer_to: Option<String>,
    /// letzter Hinweis (z. B. Weiterleitung gescheitert), Code wird in der Konsole übersetzt
    pub error: Option<Note>,
    #[serde(skip)]
    greeted: bool,
    /// Beginn der laufenden Weiterleitung (Unix-Sekunden)
    #[serde(skip)]
    transfer_since: Option<i64>,
}

/// Nach so vielen Sekunden ohne Ergebnis gilt eine Weiterleitung als gescheitert.
pub const TRANSFER_TIMEOUT: i64 = 60;

/// Hinweis zu einem Anruf in der Warteschlange
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    /// `unreachable` (Ziel nicht erreicht) oder ein Fehlercode wie `call.graph`
    pub code: String,
    /// Ziel der Weiterleitung, falls bekannt
    pub target: String,
    /// deutsche Meldung (Rückfall)
    pub text: String,
}

/// Hinweis für die Konsole, wenn eine Weiterleitung nicht geklappt hat.
fn transfer_hint(target: &str) -> Note {
    let text = if target.is_empty() {
        "Weiterleitung nicht zustande gekommen – Anruf wartet wieder".into()
    } else {
        format!("{target} nicht erreicht – Anruf wartet wieder")
    };
    Note {
        code: "unreachable".into(),
        target: target.to_string(),
        text,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Stats {
    pub day: NaiveDate,
    /// vom Vermittler übernommen
    pub answered: u32,
    /// direkt weitergeleitet (Vermittler)
    pub transferred: u32,
    /// an das Überlaufziel gegangen
    pub overflow: u32,
    /// vom Anrufer in der Warteschlange aufgelegt
    pub abandoned: u32,
    /// ausserhalb der Öffnungszeiten
    pub closed: u32,
}

impl Stats {
    fn new(day: NaiveDate) -> Self {
        Self {
            day,
            answered: 0,
            transferred: 0,
            overflow: 0,
            abandoned: 0,
            closed: 0,
        }
    }
}

pub struct Hub {
    cfg: Arc<Config>,
    entra: Arc<Entra>,
    http: reqwest::Client,
    calls: Mutex<HashMap<String, Call>>,
    stats: Mutex<Stats>,
    /// geltende Einstellungen (in der Konsole änderbar)
    active: std::sync::RwLock<Active>,
}

/// Gesprächs-ID aus `/communications/calls/{id}` oder `/app/calls/{id}/operations/…`
fn call_id(resource_url: &str) -> Option<String> {
    let rest = resource_url.split("calls/").nth(1)?;
    let id = rest.split('/').next()?;
    (!id.is_empty()).then(|| id.to_string())
}

/// Nummer für Logs kürzen (Datenschutz)
fn masked(n: &str) -> String {
    if n.len() > 6 {
        format!("{}…{}", &n[..4], &n[n.len() - 2..])
    } else {
        n.to_string()
    }
}

impl Hub {
    pub fn new(cfg: Arc<Config>, entra: Arc<Entra>, active: Active) -> Arc<Self> {
        let today = cfg.local_now().date_naive();
        Arc::new(Self {
            cfg,
            entra,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .expect("HTTP-Client"),
            calls: Mutex::new(HashMap::new()),
            stats: Mutex::new(Stats::new(today)),
            active: std::sync::RwLock::new(active),
        })
    }

    /// Aktuelle Einstellungen (Kopie)
    pub fn active(&self) -> Active {
        self.active.read().expect("Einstellungen").clone()
    }

    /// Neue Einstellungen übernehmen (gilt sofort)
    pub fn set_active(&self, a: Active) {
        *self.active.write().expect("Einstellungen") = a;
    }

    fn hold(&self) -> String {
        self.active
            .read()
            .expect("Einstellungen")
            .hold_prompt
            .clone()
    }

    fn is_open(&self) -> bool {
        self.active
            .read()
            .expect("Einstellungen")
            .is_open(&self.cfg.local_now())
    }

    // ---------- Graph ----------

    async fn graph(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(), String> {
        let token = self.entra.graph_token().await?;
        let mut req = self
            .http
            .request(method, format!("{GRAPH}{path}"))
            .bearer_auth(token);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let res = req
            .send()
            .await
            .map_err(|e| format!("Graph nicht erreichbar: {e}"))?;
        if res.status().is_success() {
            return Ok(());
        }
        let status = res.status();
        let text = res.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
            .unwrap_or(text);
        Err(format!("Graph {status}: {msg}"))
    }

    fn prompt(&self, name: &str) -> Value {
        json!({
            "@odata.type": "#microsoft.graph.mediaPrompt",
            "mediaInfo": {
                "@odata.type": "#microsoft.graph.mediaInfo",
                "uri": format!("{}/prompts/{name}.wav", self.cfg.public_url),
                "resourceId": uuid::Uuid::new_v4().to_string(),
            }
        })
    }

    async fn answer(&self, id: &str) -> Result<(), String> {
        let body = json!({
            "callbackUri": format!("{}/calling", self.cfg.public_url),
            "acceptedModalities": ["audio"],
            "mediaConfig": { "@odata.type": "#microsoft.graph.serviceHostedMediaConfig" }
        });
        self.graph(
            reqwest::Method::POST,
            &format!("/communications/calls/{id}/answer"),
            Some(body),
        )
        .await
    }

    async fn play(&self, id: &str, names: &[&str]) {
        let body = json!({
            "clientContext": uuid::Uuid::new_v4().to_string(),
            "prompts": names.iter().map(|n| self.prompt(n)).collect::<Vec<_>>(),
        });
        if let Err(e) = self
            .graph(
                reqwest::Method::POST,
                &format!("/communications/calls/{id}/playPrompt"),
                Some(body),
            )
            .await
        {
            tracing::warn!("Ansage für {id} nicht abspielbar: {e}");
        }
    }

    async fn hangup_graph(&self, id: &str) -> Result<(), String> {
        self.graph(
            reqwest::Method::DELETE,
            &format!("/communications/calls/{id}"),
            None,
        )
        .await
    }

    async fn transfer_graph(&self, id: &str, target: &Target) -> Result<(), String> {
        // laufende Ansage abbrechen, Fehler sind hier unkritisch
        let _ = self
            .graph(
                reqwest::Method::POST,
                &format!("/communications/calls/{id}/cancelMediaProcessing"),
                Some(json!({ "clientContext": uuid::Uuid::new_v4().to_string() })),
            )
            .await;
        let identity = match target {
            Target::User(oid) => json!({
                "@odata.type": "#microsoft.graph.identitySet",
                "user": { "@odata.type": "#microsoft.graph.identity", "id": oid, "tenantId": self.entra.tenant_id }
            }),
            Target::Phone(n) => json!({
                "@odata.type": "#microsoft.graph.identitySet",
                "phone": { "@odata.type": "#microsoft.graph.identity", "id": n }
            }),
        };
        let mut info = json!({
            "@odata.type": "#microsoft.graph.invitationParticipantInfo",
            "identity": identity,
        });
        if matches!(target, Target::Phone(_)) {
            info["languageId"] = json!(self.active().language_id());
            info["region"] = json!(self.cfg.region);
        }
        let body = json!({
            "transferTarget": info,
            "clientContext": uuid::Uuid::new_v4().to_string(),
        });
        self.graph(
            reqwest::Method::POST,
            &format!("/communications/calls/{id}/transfer"),
            Some(body),
        )
        .await
    }

    // ---------- Benachrichtigungen ----------

    /// Verarbeitet eine (bereits authentisierte) Benachrichtigung der Calling-Plattform.
    pub async fn notify(self: &Arc<Self>, body: Value) {
        let Some(items) = body["value"].as_array() else {
            return;
        };
        for n in items {
            if tracing::enabled!(tracing::Level::DEBUG) {
                let raw = n.to_string();
                tracing::debug!("Meldung: {}", raw.chars().take(1500).collect::<String>());
            }
            let url = n["resourceUrl"].as_str().unwrap_or_default();
            let Some(id) = call_id(url) else { continue };
            let data = &n["resourceData"];
            let change = n["changeType"].as_str().unwrap_or_default();
            match data["@odata.type"].as_str().unwrap_or_default() {
                "#microsoft.graph.call" => self.on_call(&id, change, data).await,
                "#microsoft.graph.playPromptOperation" => {
                    if data["status"].as_str() == Some("completed") {
                        self.on_prompt_done(&id).await;
                    }
                }
                other => tracing::debug!("Benachrichtigung {other} für {id} ignoriert"),
            }
        }
    }

    async fn on_call(self: &Arc<Self>, id: &str, change: &str, data: &Value) {
        let state = data["state"].as_str().unwrap_or_default();
        if change == "deleted" || state == "terminated" {
            let gone = self.calls.lock().await.remove(id);
            if let Some(c) = gone {
                let reason = data["resultInfo"]["message"].as_str().unwrap_or("");
                tracing::info!("Gespräch {id} beendet ({:?}) {reason}", c.phase);
                if c.phase == Phase::Waiting {
                    self.count(|s| s.abandoned += 1).await;
                }
            }
            return;
        }
        match state {
            "incoming" => {
                let ident = &data["source"]["identity"];
                let number = ident["phone"]["id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let name = ident["user"]["displayName"]
                    .as_str()
                    .or(ident["phone"]["displayName"].as_str())
                    .map(str::to_string);
                let open = self.is_open();
                tracing::info!(
                    "Eingehend {id} von {} ({})",
                    masked(&number),
                    if open { "offen" } else { "geschlossen" }
                );
                self.calls.lock().await.insert(
                    id.to_string(),
                    Call {
                        id: id.to_string(),
                        number,
                        name,
                        arrived: Utc::now().timestamp(),
                        phase: if open { Phase::Incoming } else { Phase::Closed },
                        transfer_to: None,
                        error: None,
                        greeted: false,
                        transfer_since: None,
                    },
                );
                if !open {
                    self.count(|s| s.closed += 1).await;
                }
                if let Err(e) = self.answer(id).await {
                    tracing::warn!("Annehmen von {id} fehlgeschlagen: {e}");
                    self.calls.lock().await.remove(id);
                }
            }
            "established" => {
                let (phase, greeted) = {
                    let mut calls = self.calls.lock().await;
                    let Some(c) = calls.get_mut(id) else { return };
                    if c.phase == Phase::Transferring {
                        // Weiterleitung gescheitert: zurück in die Warteschlange
                        let msg = data["resultInfo"]["message"]
                            .as_str()
                            .unwrap_or("abgelehnt");
                        tracing::warn!(
                            "Weiterleitung {id} an {} gescheitert: code {} subcode {} – {msg}",
                            c.transfer_to.clone().unwrap_or_default(),
                            data["resultInfo"]["code"],
                            data["resultInfo"]["subcode"]
                        );
                        c.error = Some(transfer_hint(&c.transfer_to.take().unwrap_or_default()));
                        c.transfer_since = None;
                        c.phase = Phase::Waiting;
                    } else if c.phase == Phase::Incoming {
                        c.phase = Phase::Waiting;
                    }
                    let g = c.greeted;
                    c.greeted = true;
                    (c.phase, g)
                };
                match phase {
                    Phase::Waiting if !greeted => {
                        let greeting = self.active().prompt("begruessung");
                        self.play(id, &[&greeting, &self.hold()]).await
                    }
                    Phase::Waiting => self.play(id, &[&self.hold()]).await,
                    Phase::Closed if !greeted => {
                        let closed = self.active().prompt("geschlossen");
                        self.play(id, &[&closed]).await
                    }
                    _ => {}
                }
            }
            other => tracing::debug!("Gespräch {id}: Zustand {other}"),
        }
    }

    async fn on_prompt_done(self: &Arc<Self>, id: &str) {
        let phase = self.calls.lock().await.get(id).map(|c| c.phase);
        match phase {
            // Wartemusik in Schleife
            Some(Phase::Waiting) => self.play(id, &[&self.hold()]).await,
            Some(Phase::Closed) => match self.active().closed {
                Some((t, label)) => {
                    if let Err(e) = self.transfer(id, t, &label).await {
                        tracing::warn!("{e}");
                        let _ = self.hangup_graph(id).await;
                    }
                }
                None => {
                    let _ = self.hangup_graph(id).await;
                }
            },
            _ => {}
        }
    }

    async fn count(&self, f: impl FnOnce(&mut Stats)) {
        let today = self.cfg.local_now().date_naive();
        let mut s = self.stats.lock().await;
        if s.day != today {
            *s = Stats::new(today);
        }
        f(&mut s);
    }

    // ---------- Aktionen ----------

    /// Leitet ein wartendes Gespräch weiter. `label` erscheint in der Konsole.
    pub async fn transfer(&self, id: &str, target: Target, label: &str) -> Result<(), Fault> {
        {
            let mut calls = self.calls.lock().await;
            let c = calls.get_mut(id).ok_or(Fault::new("call.gone"))?;
            if c.phase == Phase::Transferring {
                return Err(Fault::new("call.busy"));
            }
            if c.phase == Phase::Incoming {
                return Err(Fault::new("call.connecting"));
            }
            c.phase = Phase::Transferring;
            c.transfer_to = Some(label.to_string());
            c.transfer_since = Some(Utc::now().timestamp());
            c.error = None;
        }
        tracing::info!("Weiterleitung {id} → {label}");
        if let Err(e) = self.transfer_graph(id, &target).await {
            let e = Fault::with("call.graph", &[&e]);
            let mut calls = self.calls.lock().await;
            if let Some(c) = calls.get_mut(id) {
                c.phase = Phase::Waiting;
                c.transfer_to = None;
                c.transfer_since = None;
                c.error = Some(Note {
                    code: e.code.into(),
                    target: label.to_string(),
                    text: e.german(),
                });
            }
            drop(calls);
            self.play(id, &[&self.hold()]).await;
            return Err(e);
        }
        Ok(())
    }

    pub async fn pickup(&self, id: &str, operator_oid: &str, name: &str) -> Result<(), Fault> {
        self.transfer(id, Target::User(operator_oid.to_string()), name)
            .await?;
        self.count(|s| s.answered += 1).await;
        Ok(())
    }

    pub async fn forward(&self, id: &str, target: Target, label: &str) -> Result<(), Fault> {
        self.transfer(id, target, label).await?;
        self.count(|s| s.transferred += 1).await;
        Ok(())
    }

    pub async fn hangup(&self, id: &str) -> Result<(), Fault> {
        if !self.calls.lock().await.contains_key(id) {
            return Err(Fault::new("call.gone"));
        }
        self.hangup_graph(id)
            .await
            .map_err(|e| Fault::with("call.graph", &[&e]))
    }

    /// Hängende Weiterleitungen zurück in die Warteschlange, danach Überlauf.
    pub async fn tick(&self) {
        let now = Utc::now().timestamp();
        let stuck: Vec<String> = {
            let mut calls = self.calls.lock().await;
            calls
                .values_mut()
                .filter(|c| {
                    c.phase == Phase::Transferring
                        && c.transfer_since.is_some_and(|t| now - t >= TRANSFER_TIMEOUT)
                })
                .map(|c| {
                    let target = c.transfer_to.take().unwrap_or_default();
                    tracing::warn!(
                        "Weiterleitung {} an {target}: nach {TRANSFER_TIMEOUT} s kein Ergebnis, zurück in die Warteschlange",
                        c.id
                    );
                    c.error = Some(transfer_hint(&target));
                    c.transfer_since = None;
                    c.phase = Phase::Waiting;
                    c.id.clone()
                })
                .collect()
        };
        for id in stuck {
            self.play(&id, &[&self.hold()]).await;
        }

        let a = self.active();
        let (Some((target, label)), secs) = (a.overflow, a.settings.overflow_seconds) else {
            return;
        };
        let due: Vec<String> = self
            .calls
            .lock()
            .await
            .values()
            .filter(|c| c.phase == Phase::Waiting && now - c.arrived >= secs as i64)
            .map(|c| c.id.clone())
            .collect();
        for id in due {
            match self.transfer(&id, target.clone(), &label).await {
                Ok(()) => self.count(|s| s.overflow += 1).await,
                Err(e) => tracing::warn!("Überlauf für {id}: {e}"),
            }
        }
    }

    /// Zustand für die Konsole
    pub async fn snapshot(&self) -> Value {
        let a = self.active();
        let open = a.is_open(&self.cfg.local_now());
        let mut list: Vec<Call> = self.calls.lock().await.values().cloned().collect();
        list.sort_by_key(|c| c.arrived);
        let now = Utc::now().timestamp();
        let waiting = list.iter().filter(|c| c.phase == Phase::Waiting).count();
        let longest = list
            .iter()
            .filter(|c| c.phase == Phase::Waiting)
            .map(|c| now - c.arrived)
            .max()
            .unwrap_or(0);
        self.count(|_| {}).await;
        let stats = self.stats.lock().await.clone();
        json!({
            "queue_name": a.settings.queue_name,
            "open": open,
            "now": now,
            "calls": list,
            "waiting": waiting,
            "longest_wait": longest,
            "overflow_seconds": a.overflow.as_ref().map(|_| a.settings.overflow_seconds),
            "overflow_label": a.overflow.as_ref().map(|o| o.1.clone()),
            "stats": stats,
        })
    }
}

/// Startet den Überlauf-Takt
pub fn spawn_ticker(hub: Arc<Hub>) {
    tokio::spawn(async move {
        let mut iv = tokio::time::interval(Duration::from_secs(5));
        loop {
            iv.tick().await;
            hub.tick().await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hinweis_bei_gescheiterter_weiterleitung() {
        let n = transfer_hint("Anna Keller");
        assert_eq!(n.code, "unreachable");
        assert_eq!(n.target, "Anna Keller");
        assert_eq!(n.text, "Anna Keller nicht erreicht – Anruf wartet wieder");
        assert!(transfer_hint("").text.contains("nicht zustande"));
    }

    #[test]
    fn targets() {
        assert_eq!(
            Target::parse("AAAAAAAA-bbbb-cccc-dddd-eeeeeeeeeeee").unwrap(),
            Target::User("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into())
        );
        assert_eq!(
            Target::parse("+41 41 870 12 34").unwrap(),
            Target::Phone("+41418701234".into())
        );
        assert_eq!(
            Target::parse("0041418701234").unwrap(),
            Target::Phone("+41418701234".into())
        );
        assert!(Target::parse("041 870 12 34").is_err());
        assert!(Target::parse("+41abc").is_err());
        assert!(Target::parse("").is_err());
    }

    #[test]
    fn ids_from_urls() {
        assert_eq!(
            call_id("/communications/calls/abc-1").as_deref(),
            Some("abc-1")
        );
        assert_eq!(
            call_id("/app/calls/abc-2/operations/x").as_deref(),
            Some("abc-2")
        );
        assert_eq!(call_id("/foo"), None);
    }

    #[test]
    fn masks_numbers() {
        assert_eq!(masked("+41791234567"), "+417…67");
        assert_eq!(masked("123"), "123");
    }
}
