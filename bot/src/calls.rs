//! Warteschlangen und Gesprächssteuerung über die Calling-API von Microsoft Graph.
//!
//! Ablauf eines Anrufs auf einem Ressourcenkonto:
//! 1. `incoming` → der Bot bestimmt die Warteschlange (über das Ressourcenkonto) und nimmt an
//!    (Medien bleiben bei Microsoft, service-hosted media).
//! 2. `established` → hat die Warteschlange mehrere Sprachen, zuerst das Sprachmenü
//!    (Taste 1, 2, …). Danach Begrüssung und Wartemusik in Schleife.
//! 3. Der Vermittler übernimmt oder leitet weiter: Der Bot übergibt das Gespräch per Transfer
//!    (an einen Teams-Benutzer oder eine Telefonnummer) und ist danach nicht mehr beteiligt.
//! 4. Ausserhalb der Öffnungszeiten: Ansage, danach Weiterleitung, Combox oder Auflegen.
//!    Ist das Ziel die Voicemail eines Teams-Benutzers und scheitert sie, übernimmt die Combox.
//! 5. Wartet ein Anruf länger als die Überlaufzeit, wird er an das Überlaufziel weitergeleitet.
//! 6. Legt ein Anrufer in der Warteschlange auf, kommt er auf die Rückrufliste.
//!    Überlaufziele sind auch die eigene Combox (`combox`) und die Voicemail eines
//!    Teams-Benutzers (`voicemail:<objekt-id>`); scheitert diese, übernimmt die Combox.
//! 7. Ein Ziel `queue:<kennung>` schiebt den Anruf in eine andere Warteschlange; die
//!    Wartezeit für den Überlauf beginnt dort neu, die angezeigte Wartezeit läuft weiter.
//!
//! Wer welche Warteschlange sieht, bestimmt [`Access`] (Gruppen in den Einstellungen).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::callbacks::{self, Kind, Store};
use crate::config::Config;
use crate::entra::{is_guid, Entra};
use crate::fault::Fault;
use crate::history::History;
use crate::settings::{language_id, prompt_name, valid_id, Active};

const GRAPH: &str = "https://graph.microsoft.com/v1.0";
/// `endpointType` (Voicemail als Ziel) gibt es nur in der Beta
const GRAPH_BETA: &str = "https://graph.microsoft.com/beta";
/// So lange warten wir nach dem Auflegen in der Combox noch auf die Aufnahme
const RECORDING_GRACE: i64 = 30;

/// Nach so vielen Sekunden ohne Ergebnis gilt eine Weiterleitung als gescheitert.
pub const TRANSFER_TIMEOUT: i64 = 60;
/// So lange wartet das Sprachmenü auf eine Taste (ab Beginn der Ansage)
pub const MENU_TIMEOUT: i64 = 20;
/// Höchstdauer einer Nachricht in der Combox
pub const VOICEMAIL_SECONDS: u32 = 120;
/// So oft darf ein Anruf höchstens in eine andere Warteschlange wandern (gegen Schleifen)
pub const MAX_HOPS: u8 = 3;
/// So lange gilt eine geprüfte Gruppenmitgliedschaft
const ACCESS_TTL: i64 = 300;

/// Ziel einer Weiterleitung
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Teams-Benutzer (Objekt-ID)
    User(String),
    /// Telefonnummer im Format E.164
    Phone(String),
    /// andere Warteschlange (Kennung)
    Queue(String),
    /// Voicemail eines Teams-Benutzers (Objekt-ID), ohne dass es bei ihm klingelt
    Voicemail(String),
    /// eigene Combox des Bots
    Combox,
}

impl Target {
    pub fn parse(s: &str) -> Result<Self, Fault> {
        let s = s.trim();
        if let Some(id) = s.strip_prefix("queue:") {
            return if valid_id(id) {
                Ok(Target::Queue(id.to_string()))
            } else {
                Err(Fault::with("target.invalid", &[&s]))
            };
        }
        if s == "combox" {
            return Ok(Target::Combox);
        }
        if let Some(id) = s.strip_prefix("voicemail:") {
            return if is_guid(id) {
                Ok(Target::Voicemail(id.to_lowercase()))
            } else {
                Err(Fault::with("target.invalid", &[&s]))
            };
        }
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
    /// Sprachmenü läuft, wartet auf eine Taste
    Menu,
    /// in der Warteschlange, Wartemusik läuft
    Waiting,
    /// Weiterleitung läuft
    Transferring,
    /// ausserhalb der Öffnungszeiten, Ansage läuft
    Closed,
    /// Combox nimmt auf
    Voicemail,
}

#[derive(Clone, Debug, Serialize)]
pub struct Call {
    pub id: String,
    /// Nummer (E.164) oder leer
    pub number: String,
    /// Anzeigename, falls die Plattform einen liefert (z. B. interner Anrufer)
    pub name: Option<String>,
    pub arrived: i64,
    /// Anrufe derselben Nummer in den letzten 30 Tagen (vor diesem)
    pub known: u32,
    pub phase: Phase,
    /// Kennung der Warteschlange
    pub queue: String,
    /// Sprache der Ansagen für diesen Anruf
    pub language: String,
    /// wohin gerade weitergeleitet wird
    pub transfer_to: Option<String>,
    /// letzter Hinweis (z. B. Weiterleitung gescheitert), Code wird in der Konsole übersetzt
    pub error: Option<Note>,
    #[serde(skip)]
    greeted: bool,
    /// ausserhalb der Öffnungszeiten angekommen
    #[serde(skip)]
    closed: bool,
    /// Beginn der laufenden Weiterleitung (Unix-Sekunden)
    #[serde(skip)]
    transfer_since: Option<i64>,
    /// Beginn des Sprachmenüs (Unix-Sekunden)
    #[serde(skip)]
    menu_since: Option<i64>,
    /// in der aktuellen Warteschlange seit (für den Überlauf)
    #[serde(skip)]
    queued: i64,
    /// so oft in eine andere Warteschlange verschoben
    #[serde(skip)]
    hops: u8,
    /// laufende Übergabe an die Voicemail eines Teams-Benutzers (Anzeige des Ziels)
    #[serde(skip)]
    voicemail_of: Option<String>,
    /// Übergabe an die Teams-Voicemail ist gescheitert: Überlauf geht in die eigene Combox
    #[serde(skip)]
    voicemail_failed: bool,
    /// Ergebnis der Aufnahme ist verarbeitet
    #[serde(skip)]
    recorded: bool,
}

impl Call {
    /// Weiterleitung nicht zustande gekommen: zurück in die Warteschlange
    fn back_to_waiting(&mut self) {
        self.phase = Phase::Waiting;
        self.transfer_to = None;
        self.transfer_since = None;
        if self.voicemail_of.take().is_some() {
            self.voicemail_failed = true;
        }
    }

    /// Was nach dem Ende des Gesprächs zu tun ist
    fn ending(&self) -> Ending {
        match self.phase {
            Phase::Waiting | Phase::Menu if !self.closed => Ending::Missed,
            Phase::Transferring if self.voicemail_of.is_some() => Ending::ToVoicemail,
            Phase::Voicemail if !self.recorded => Ending::AwaitRecording,
            _ => Ending::Nothing,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Ending {
    /// verbunden oder schon verarbeitet
    Nothing,
    /// in der Warteschlange aufgelegt
    Missed,
    /// an die Voicemail eines Teams-Benutzers übergeben
    ToVoicemail,
    /// in der Combox aufgelegt, die Aufnahme kann noch kommen
    AwaitRecording,
}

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

#[derive(Clone, Debug, Default, Serialize)]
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
    /// Nachrichten in der Combox
    pub voicemail: u32,
}

impl Stats {
    fn new(day: NaiveDate) -> Self {
        Self {
            day,
            ..Self::default()
        }
    }

    fn add(&mut self, o: &Stats) {
        self.answered += o.answered;
        self.transferred += o.transferred;
        self.overflow += o.overflow;
        self.abandoned += o.abandoned;
        self.closed += o.closed;
        self.voicemail += o.voicemail;
    }
}

/// Tageszahlen pro Warteschlange
struct Daily {
    day: NaiveDate,
    per: HashMap<String, Stats>,
}

/// Welche Warteschlangen ein Vermittler sieht und bedienen darf
#[derive(Clone, Debug, PartialEq)]
pub struct Access {
    /// alle (Rolle Vermittlung.Admin, Aufsichtsgruppe oder keine Gruppen eingerichtet)
    pub all: bool,
    pub queues: BTreeSet<String>,
}

impl Access {
    pub fn everything() -> Self {
        Self {
            all: true,
            queues: BTreeSet::new(),
        }
    }

    pub fn sees(&self, queue: &str) -> bool {
        self.all || self.queues.contains(queue)
    }

    /// Zugriff aus den Einstellungen und den Gruppen, in denen der Benutzer Mitglied ist
    pub fn compute(a: &Active, admin: bool, member: &BTreeSet<String>) -> Self {
        if admin
            || a.settings
                .supervisor_groups
                .iter()
                .any(|g| member.contains(g))
        {
            return Self::everything();
        }
        let queues: BTreeSet<String> = a
            .queues
            .iter()
            .filter(|q| q.s.groups.is_empty() || q.s.groups.iter().any(|g| member.contains(g)))
            .map(|q| q.s.id.clone())
            .collect();
        Self {
            all: queues.len() == a.queues.len(),
            queues,
        }
    }
}

/// Ein Ressourcenkonto, das schon angerufen wurde (Hilfe beim Einrichten)
#[derive(Clone, Debug, Serialize)]
pub struct SeenEntry {
    pub id: String,
    pub name: String,
    pub last: i64,
}

pub struct Hub {
    cfg: Arc<Config>,
    entra: Arc<Entra>,
    http: reqwest::Client,
    calls: Mutex<HashMap<String, Call>>,
    /// in der Combox aufgelegt, Aufnahme noch ausstehend (mit Zeitpunkt)
    ended: Mutex<HashMap<String, (Call, i64)>>,
    stats: Mutex<Daily>,
    history: History,
    /// geprüfte Gruppenmitgliedschaften: Benutzer → (Zeitpunkt, Gruppen)
    members: Mutex<HashMap<String, (i64, BTreeSet<String>)>>,
    /// geltende Einstellungen (in der Konsole änderbar)
    active: std::sync::RwLock<Active>,
    pub callbacks: Store,
    seen: Mutex<BTreeMap<String, SeenEntry>>,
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

/// Angerufenes Ressourcenkonto aus der Meldung `incoming` (Objekt-ID und Anzeigename)
fn entry_of(data: &Value) -> (String, String) {
    let targets = data["targets"].as_array().cloned().unwrap_or_default();
    for t in targets {
        let ident = &t["identity"];
        for kind in ["applicationInstance", "application"] {
            if let Some(id) = ident[kind]["id"].as_str() {
                let name = ident[kind]["displayName"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                return (id.to_lowercase(), name);
            }
        }
    }
    (String::new(), String::new())
}

/// Taste aus einer Tonmeldung: tone1 → 1
fn tone_digit(data: &Value) -> Option<usize> {
    let tone = data["toneInfo"]["tone"].as_str()?;
    tone.strip_prefix("tone")?.parse().ok()
}

/// Namen der Ansagen für das Sprachmenü, z. B. menu-fr-1, menu-de-2
fn menu_prompts(languages: &[String]) -> Vec<String> {
    languages
        .iter()
        .enumerate()
        .map(|(i, l)| format!("menu-{l}-{}", i + 1))
        .collect()
}

impl Hub {
    pub fn new(cfg: Arc<Config>, entra: Arc<Entra>, active: Active) -> Arc<Self> {
        let today = cfg.local_now().date_naive();
        let callbacks = Store::load(&cfg.data_dir);
        let history = History::load(&cfg.data_dir);
        Arc::new(Self {
            cfg,
            entra,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .expect("HTTP-Client"),
            calls: Mutex::new(HashMap::new()),
            ended: Mutex::new(HashMap::new()),
            stats: Mutex::new(Daily {
                day: today,
                per: HashMap::new(),
            }),
            history,
            members: Mutex::new(HashMap::new()),
            active: std::sync::RwLock::new(active),
            callbacks,
            seen: Mutex::new(BTreeMap::new()),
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

    /// Ressourcenkonten, die schon angerufen wurden
    pub async fn seen_entries(&self) -> Vec<SeenEntry> {
        self.seen.lock().await.values().cloned().collect()
    }

    /// Welche Warteschlangen ein Vermittler sieht. Gruppen werden über Graph geprüft
    /// (checkMemberGroups) und 5 Minuten zwischengespeichert. Scheitert die Prüfung,
    /// bleiben nur Warteschlangen ohne Gruppen sichtbar.
    pub async fn access(&self, oid: &str, admin: bool) -> Access {
        let a = self.active();
        if admin {
            return Access::everything();
        }
        let wanted: BTreeSet<String> = a
            .settings
            .supervisor_groups
            .iter()
            .chain(a.queues.iter().flat_map(|q| q.s.groups.iter()))
            .cloned()
            .collect();
        if wanted.is_empty() {
            return Access::everything();
        }
        let now = Utc::now().timestamp();
        let cached = self
            .members
            .lock()
            .await
            .get(oid)
            .filter(|(t, _)| now - t < ACCESS_TTL)
            .map(|(_, g)| g.clone());
        let member = match cached {
            Some(g) => g,
            None => match self.entra.member_groups(oid, &wanted).await {
                Ok(g) => {
                    self.members
                        .lock()
                        .await
                        .insert(oid.to_string(), (now, g.clone()));
                    g
                }
                Err(e) => {
                    tracing::warn!("Gruppen von {oid} nicht prüfbar: {e}");
                    BTreeSet::new()
                }
            },
        };
        Access::compute(&a, false, &member)
    }

    /// Geänderte Einstellungen: geprüfte Mitgliedschaften verwerfen
    pub async fn forget_members(&self) {
        self.members.lock().await.clear();
    }

    /// Warteschlange eines laufenden Gesprächs
    pub async fn queue_of(&self, id: &str) -> Option<String> {
        self.calls.lock().await.get(id).map(|c| c.queue.clone())
    }

    fn hold(&self) -> String {
        self.active
            .read()
            .expect("Einstellungen")
            .hold_prompt
            .clone()
    }

    // ---------- Graph ----------

    async fn graph(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(), String> {
        self.graph_at(GRAPH, method, path, body).await
    }

    async fn graph_at(
        &self,
        base: &str,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(), String> {
        let token = self.entra.graph_token().await?;
        let mut req = self
            .http
            .request(method, format!("{base}{path}"))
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

    async fn play<S: AsRef<str>>(&self, id: &str, names: &[S]) {
        let body = json!({
            "clientContext": uuid::Uuid::new_v4().to_string(),
            "prompts": names.iter().map(|n| self.prompt(n.as_ref())).collect::<Vec<_>>(),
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

    async fn cancel_media(&self, id: &str) {
        let _ = self
            .graph(
                reqwest::Method::POST,
                &format!("/communications/calls/{id}/cancelMediaProcessing"),
                Some(json!({ "clientContext": uuid::Uuid::new_v4().to_string() })),
            )
            .await;
    }

    async fn subscribe_tones(&self, id: &str) {
        if let Err(e) = self
            .graph(
                reqwest::Method::POST,
                &format!("/communications/calls/{id}/subscribeToTone"),
                Some(json!({ "clientContext": uuid::Uuid::new_v4().to_string() })),
            )
            .await
        {
            tracing::warn!("Tasten für {id} nicht abonniert: {e}");
        }
    }

    /// Combox: Ansage, Signalton, Aufnahme bis 2 Minuten (Ende mit # oder Stille)
    async fn record(&self, id: &str, prompt: &str) -> Result<(), String> {
        let body = json!({
            "clientContext": uuid::Uuid::new_v4().to_string(),
            "prompts": [self.prompt(prompt)],
            "bargeInAllowed": false,
            "initialSilenceTimeoutInSeconds": 10,
            "maxSilenceTimeoutInSeconds": 5,
            "maxRecordDurationInSeconds": VOICEMAIL_SECONDS,
            "playBeep": true,
            "stopTones": ["#"],
        });
        self.graph(
            reqwest::Method::POST,
            &format!("/communications/calls/{id}/recordResponse"),
            Some(body),
        )
        .await
    }

    /// Aufnahme der Combox herunterladen (Adresse und Token aus der Meldung)
    async fn download(&self, location: &str, token: &str) -> Result<Vec<u8>, String> {
        if !location.starts_with("https://") {
            return Err("Aufnahme ohne https-Adresse".into());
        }
        let res = self
            .http
            .get(location)
            .bearer_auth(token)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| format!("Aufnahme nicht abrufbar: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("Aufnahme nicht abrufbar: {}", res.status()));
        }
        let b = res.bytes().await.map_err(|e| e.to_string())?;
        if b.len() > 20 * 1024 * 1024 {
            return Err("Aufnahme zu gross".into());
        }
        Ok(b.to_vec())
    }

    async fn hangup_graph(&self, id: &str) -> Result<(), String> {
        self.graph(
            reqwest::Method::DELETE,
            &format!("/communications/calls/{id}"),
            None,
        )
        .await
    }

    async fn transfer_graph(&self, id: &str, target: &Target, lang: &str) -> Result<(), String> {
        // laufende Ansage abbrechen, Fehler sind hier unkritisch
        self.cancel_media(id).await;
        let identity = match target {
            Target::User(oid) | Target::Voicemail(oid) => json!({
                "@odata.type": "#microsoft.graph.identitySet",
                "user": { "@odata.type": "#microsoft.graph.identity", "id": oid, "tenantId": self.entra.tenant_id }
            }),
            Target::Phone(n) => json!({
                "@odata.type": "#microsoft.graph.identitySet",
                "phone": { "@odata.type": "#microsoft.graph.identity", "id": n }
            }),
            Target::Queue(_) | Target::Combox => {
                return Err("Warteschlange und Combox sind keine Graph-Ziele".into())
            }
        };
        let mut info = json!({
            "@odata.type": "#microsoft.graph.invitationParticipantInfo",
            "identity": identity,
        });
        if matches!(target, Target::Phone(_)) {
            info["languageId"] = json!(language_id(lang));
            info["region"] = json!(self.cfg.region);
        }
        let base = if matches!(target, Target::Voicemail(_)) {
            info["endpointType"] = json!("voicemail");
            GRAPH_BETA
        } else {
            GRAPH
        };
        let body = json!({
            "transferTarget": info,
            "clientContext": uuid::Uuid::new_v4().to_string(),
        });
        self.graph_at(
            base,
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
                "#microsoft.graph.recordOperation" => {
                    if data["status"].as_str() == Some("completed") {
                        self.on_recorded(&id, data).await;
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
                let now = Utc::now().timestamp();
                match c.ending() {
                    Ending::Missed => self.missed(&c, now).await,
                    Ending::ToVoicemail => {
                        if !c.number.is_empty() {
                            self.callbacks
                                .add_forwarded(
                                    &c.number,
                                    c.name.clone(),
                                    &c.queue,
                                    now - c.arrived,
                                    c.voicemail_of.as_deref().unwrap_or_default(),
                                )
                                .await;
                        }
                    }
                    Ending::AwaitRecording => {
                        self.ended.lock().await.insert(id.to_string(), (c, now));
                    }
                    Ending::Nothing => {}
                }
            }
            return;
        }
        match state {
            "incoming" => self.on_incoming(id, data).await,
            "established" => {
                if let Some(d) = tone_digit(data) {
                    self.on_tone(id, d).await;
                    return;
                }
                self.on_established(id, data).await;
            }
            other => tracing::debug!("Gespräch {id}: Zustand {other}"),
        }
    }

    async fn on_incoming(self: &Arc<Self>, id: &str, data: &Value) {
        let ident = &data["source"]["identity"];
        let number = ident["phone"]["id"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let name = ident["user"]["displayName"]
            .as_str()
            .or(ident["phone"]["displayName"].as_str())
            .map(str::to_string);
        let (entry, entry_name) = entry_of(data);
        if !entry.is_empty() {
            self.seen.lock().await.insert(
                entry.clone(),
                SeenEntry {
                    id: entry.clone(),
                    name: entry_name.clone(),
                    last: Utc::now().timestamp(),
                },
            );
        }
        let known = self.history.record(&number).await;
        let a = self.active();
        let q = a.queue_for(&entry);
        let open = q.is_open(&self.cfg.local_now());
        tracing::info!(
            "Eingehend {id} von {} an «{}» ({entry}) → Warteschlange {} ({})",
            masked(&number),
            entry_name,
            q.s.id,
            if open { "offen" } else { "geschlossen" }
        );
        self.calls.lock().await.insert(
            id.to_string(),
            Call {
                id: id.to_string(),
                number,
                name,
                arrived: Utc::now().timestamp(),
                known,
                phase: if open { Phase::Incoming } else { Phase::Closed },
                queue: q.s.id.clone(),
                language: q.language().to_string(),
                transfer_to: None,
                error: None,
                greeted: false,
                closed: !open,
                transfer_since: None,
                menu_since: None,
                queued: Utc::now().timestamp(),
                hops: 0,
                voicemail_of: None,
                voicemail_failed: false,
                recorded: false,
            },
        );
        if !open {
            self.count(&q.s.id, |s| s.closed += 1).await;
        }
        if let Err(e) = self.answer(id).await {
            tracing::warn!("Annehmen von {id} fehlgeschlagen: {e}");
            self.calls.lock().await.remove(id);
        }
    }

    async fn on_established(self: &Arc<Self>, id: &str, data: &Value) {
        let a = self.active();
        let (first, menu) = {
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
                c.back_to_waiting();
            }
            let first = !c.greeted;
            c.greeted = true;
            let langs = a
                .queue(&c.queue)
                .map(|q| q.s.languages.clone())
                .unwrap_or_default();
            let menu = if first && langs.len() > 1 {
                c.phase = Phase::Menu;
                c.menu_since = Some(Utc::now().timestamp());
                Some(langs)
            } else {
                None
            };
            (first, menu)
        };
        if let Some(langs) = menu {
            self.subscribe_tones(id).await;
            self.play(id, &menu_prompts(&langs)).await;
        } else if first {
            self.proceed(id).await;
        } else {
            self.resume(id).await;
        }
    }

    /// Nach einer gescheiterten Weiterleitung: Wartemusik. Ausserhalb der Öffnungszeiten
    /// nimmt stattdessen die Combox auf, wenn die Teams-Voicemail nicht erreichbar war.
    async fn resume(self: &Arc<Self>, id: &str) {
        let combox = match self.calls.lock().await.get(id) {
            Some(c) if c.phase == Phase::Waiting => c.closed && c.voicemail_failed,
            _ => return,
        };
        if !combox {
            self.play(id, &[self.hold()]).await;
            return;
        }
        tracing::warn!("Gespräch {id}: Teams-Voicemail nicht erreicht, stattdessen Combox");
        if let Err(e) = self.to_voicemail(id).await {
            tracing::warn!("Combox für {id} nicht gestartet: {e}");
            let _ = self.hangup_graph(id).await;
        }
    }

    /// Taste im Sprachmenü
    async fn on_tone(self: &Arc<Self>, id: &str, digit: usize) {
        let a = self.active();
        let chosen = {
            let mut calls = self.calls.lock().await;
            let Some(c) = calls.get_mut(id) else { return };
            if c.phase != Phase::Menu {
                return;
            }
            let Some(l) = a
                .queue(&c.queue)
                .and_then(|q| digit.checked_sub(1).and_then(|i| q.s.languages.get(i)))
            else {
                return;
            };
            c.language = l.clone();
            c.menu_since = None;
            l.clone()
        };
        tracing::info!("Gespräch {id}: Sprache {chosen} gewählt");
        self.cancel_media(id).await;
        self.proceed(id).await;
    }

    /// Nach dem Sprachmenü bzw. direkt: Warteschlange oder Ansage ausserhalb der Zeiten
    async fn proceed(self: &Arc<Self>, id: &str) {
        let a = self.active();
        let (closed, lang, queue) = {
            let mut calls = self.calls.lock().await;
            let Some(c) = calls.get_mut(id) else { return };
            c.menu_since = None;
            c.phase = if c.closed {
                Phase::Closed
            } else {
                Phase::Waiting
            };
            (c.closed, c.language.clone(), c.queue.clone())
        };
        let Some(q) = a.queue(&queue) else { return };
        if !closed {
            let greeting = prompt_name("begruessung", &lang);
            self.play(id, &[greeting, self.hold()]).await;
            return;
        }
        if q.s.voicemail {
            if let Some(c) = self.calls.lock().await.get_mut(id) {
                c.phase = Phase::Voicemail;
            }
            if let Err(e) = self.record(id, &prompt_name("combox", &lang)).await {
                tracing::warn!("Combox für {id} nicht gestartet: {e}");
                let _ = self.hangup_graph(id).await;
            }
        } else {
            self.play(id, &[prompt_name("geschlossen", &lang)]).await;
        }
    }

    async fn on_prompt_done(self: &Arc<Self>, id: &str) {
        let (phase, queue) = match self.calls.lock().await.get(id) {
            Some(c) => (c.phase, c.queue.clone()),
            None => return,
        };
        match phase {
            // Wartemusik in Schleife
            Phase::Waiting => self.play(id, &[self.hold()]).await,
            Phase::Closed => {
                let closed = self.active().queue(&queue).and_then(|q| q.closed.clone());
                match closed {
                    Some((t, label)) => {
                        let voicemail = matches!(t, Target::Voicemail(_));
                        if let Err(e) = self.transfer(id, t, &label).await {
                            tracing::warn!("{e}");
                            if voicemail {
                                self.resume(id).await;
                            } else {
                                let _ = self.hangup_graph(id).await;
                            }
                        }
                    }
                    None => {
                        let _ = self.hangup_graph(id).await;
                    }
                }
            }
            _ => {}
        }
    }

    /// Combox fertig: Aufnahme holen, auf die Rückrufliste setzen, auflegen
    async fn on_recorded(self: &Arc<Self>, id: &str, data: &Value) {
        // auch nach dem Auflegen: Die Aufnahme kann nach dem Gesprächsende gemeldet werden
        let live = {
            let mut calls = self.calls.lock().await;
            match calls.get_mut(id) {
                // inzwischen übernommen oder schon verarbeitet
                Some(c) if c.phase != Phase::Voicemail || c.recorded => return,
                Some(c) => {
                    c.recorded = true;
                    Some(c.clone())
                }
                None => None,
            }
        };
        let hung_up = live.is_none();
        let c = match live {
            Some(c) => c,
            None => match self.ended.lock().await.remove(id) {
                Some((c, _)) => c,
                None => return,
            },
        };
        let mut saved = false;
        let location = data["recordingLocation"].as_str().unwrap_or_default();
        let token = data["recordingAccessToken"].as_str().unwrap_or_default();
        if !location.is_empty() {
            match self.download(location, token).await {
                Ok(audio) => {
                    let secs = callbacks::wav_length(&audio);
                    if secs >= 1.0 || audio.len() > 16_000 {
                        saved = true;
                        self.count(&c.queue, |s| s.voicemail += 1).await;
                        self.callbacks
                            .add(
                                &c.number,
                                c.name.clone(),
                                &c.queue,
                                Kind::Voicemail,
                                0,
                                Some((&audio, secs)),
                            )
                            .await;
                        tracing::info!("Nachricht von {} gespeichert", masked(&c.number));
                    }
                }
                Err(e) => tracing::warn!("Combox {id}: {e}"),
            }
        }
        // hat gewartet und keine Nachricht hinterlassen: trotzdem zurückrufen
        if !saved && !c.closed {
            self.missed(&c, Utc::now().timestamp()).await;
        }
        if !hung_up {
            let _ = self.hangup_graph(id).await;
        }
    }

    /// Anrufer hat gewartet und wurde nicht verbunden: zählen und auf die Rückrufliste
    async fn missed(&self, c: &Call, end: i64) {
        self.count(&c.queue, |s| s.abandoned += 1).await;
        if !c.number.is_empty() {
            self.callbacks
                .add(
                    &c.number,
                    c.name.clone(),
                    &c.queue,
                    Kind::Abandoned,
                    end - c.arrived,
                    None,
                )
                .await;
        }
    }

    async fn count(&self, queue: &str, f: impl FnOnce(&mut Stats)) {
        let today = self.cfg.local_now().date_naive();
        let mut d = self.stats.lock().await;
        if d.day != today {
            d.day = today;
            d.per.clear();
        }
        f(d.per
            .entry(queue.to_string())
            .or_insert_with(|| Stats::new(today)));
    }

    /// Tageszahlen: pro Warteschlange und zusammen (nur sichtbare Warteschlangen)
    async fn stats_for(&self, access: &Access) -> (Stats, HashMap<String, Stats>) {
        let today = self.cfg.local_now().date_naive();
        let mut d = self.stats.lock().await;
        if d.day != today {
            d.day = today;
            d.per.clear();
        }
        let mut sum = Stats::new(today);
        let mut per = HashMap::new();
        for (q, s) in d.per.iter().filter(|(q, _)| access.sees(q)) {
            sum.add(s);
            per.insert(q.clone(), s.clone());
        }
        (sum, per)
    }

    // ---------- Aktionen ----------

    /// Schiebt ein Gespräch in eine andere Warteschlange. Ist sie geschlossen, gilt ihr
    /// Verhalten ausserhalb der Öffnungszeiten.
    async fn requeue(self: &Arc<Self>, id: &str, queue: &str) -> Result<(), Fault> {
        let a = self.active();
        let q = a
            .queue(queue)
            .ok_or_else(|| Fault::with("target.queue", &[&queue]))?;
        let open = q.is_open(&self.cfg.local_now());
        let was = {
            let mut calls = self.calls.lock().await;
            let c = calls.get_mut(id).ok_or(Fault::new("call.gone"))?;
            match c.phase {
                Phase::Transferring => return Err(Fault::new("call.busy")),
                Phase::Incoming | Phase::Menu => return Err(Fault::new("call.connecting")),
                Phase::Voicemail => return Err(Fault::new("call.not_waiting")),
                _ => {}
            }
            if c.queue == queue {
                return Err(Fault::with("target.queue", &[&queue]));
            }
            if c.hops >= MAX_HOPS {
                return Err(Fault::new("call.loop"));
            }
            let was = c.phase;
            c.hops += 1;
            c.queue = queue.to_string();
            c.queued = Utc::now().timestamp();
            c.error = None;
            c.transfer_to = None;
            c.transfer_since = None;
            c.voicemail_failed = false;
            if !q.s.languages.contains(&c.language) {
                c.language = q.language().to_string();
            }
            c.closed = !open;
            if open {
                c.phase = Phase::Waiting;
            }
            was
        };
        tracing::info!("Gespräch {id} → Warteschlange {queue}");
        if !open {
            self.count(queue, |s| s.closed += 1).await;
            self.cancel_media(id).await;
            self.proceed(id).await;
        } else if was != Phase::Waiting {
            self.cancel_media(id).await;
            let lang = self
                .calls
                .lock()
                .await
                .get(id)
                .map(|c| c.language.clone())
                .unwrap_or_default();
            self.play(id, &[prompt_name("begruessung", &lang), self.hold()])
                .await;
        }
        Ok(())
    }

    /// Leitet ein wartendes Gespräch weiter. `label` erscheint in der Konsole.
    pub async fn transfer(
        self: &Arc<Self>,
        id: &str,
        target: Target,
        label: &str,
    ) -> Result<(), Fault> {
        if let Target::Queue(q) = &target {
            return self.requeue(id, q).await;
        }
        if target == Target::Combox {
            return self.to_voicemail(id).await;
        }
        let lang = {
            let mut calls = self.calls.lock().await;
            let c = calls.get_mut(id).ok_or(Fault::new("call.gone"))?;
            if c.phase == Phase::Transferring {
                return Err(Fault::new("call.busy"));
            }
            if matches!(c.phase, Phase::Incoming | Phase::Menu) {
                return Err(Fault::new("call.connecting"));
            }
            c.phase = Phase::Transferring;
            c.transfer_to = Some(label.to_string());
            c.voicemail_of = matches!(target, Target::Voicemail(_)).then(|| label.to_string());
            c.transfer_since = Some(Utc::now().timestamp());
            c.error = None;
            c.language.clone()
        };
        tracing::info!("Weiterleitung {id} → {label}");
        if let Err(e) = self.transfer_graph(id, &target, &lang).await {
            let e = Fault::with("call.graph", &[&e]);
            let mut calls = self.calls.lock().await;
            if let Some(c) = calls.get_mut(id) {
                c.back_to_waiting();
                c.error = Some(Note {
                    code: e.code.into(),
                    target: label.to_string(),
                    text: e.german(),
                });
            }
            drop(calls);
            self.play(id, &[self.hold()]).await;
            return Err(e);
        }
        Ok(())
    }

    async fn number_of(&self, id: &str) -> String {
        self.calls
            .lock()
            .await
            .get(id)
            .map(|c| c.number.clone())
            .unwrap_or_default()
    }

    pub async fn pickup(
        self: &Arc<Self>,
        id: &str,
        operator_oid: &str,
        name: &str,
    ) -> Result<(), Fault> {
        let number = self.number_of(id).await;
        let queue = self.queue_of(id).await.unwrap_or_default();
        self.transfer(id, Target::User(operator_oid.to_string()), name)
            .await?;
        self.count(&queue, |s| s.answered += 1).await;
        self.callbacks.resolve_number(&number).await;
        Ok(())
    }

    pub async fn forward(
        self: &Arc<Self>,
        id: &str,
        target: Target,
        label: &str,
    ) -> Result<(), Fault> {
        let number = self.number_of(id).await;
        let queue = self.queue_of(id).await.unwrap_or_default();
        let to_queue = matches!(target, Target::Queue(_));
        if target == Target::Combox {
            return self.to_voicemail(id).await;
        }
        self.transfer(id, target, label).await?;
        self.count(&queue, |s| s.transferred += 1).await;
        // in eine andere Warteschlange: der Anrufer ist noch nicht verbunden
        if !to_queue {
            self.callbacks.resolve_number(&number).await;
        }
        Ok(())
    }

    /// Wartenden Anrufer in die Combox schicken (Nachricht hinterlassen)
    pub async fn to_voicemail(&self, id: &str) -> Result<(), Fault> {
        let lang = {
            let mut calls = self.calls.lock().await;
            let c = calls.get_mut(id).ok_or(Fault::new("call.gone"))?;
            if c.phase != Phase::Waiting {
                return Err(Fault::new("call.not_waiting"));
            }
            c.phase = Phase::Voicemail;
            c.error = None;
            c.language.clone()
        };
        tracing::info!("Gespräch {id} → Combox");
        self.cancel_media(id).await;
        if let Err(e) = self.record(id, &prompt_name("combox", &lang)).await {
            if let Some(c) = self.calls.lock().await.get_mut(id) {
                c.phase = Phase::Waiting;
            }
            self.play(id, &[self.hold()]).await;
            return Err(Fault::with("call.graph", &[&e]));
        }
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

    /// Hängende Weiterleitungen zurück, Sprachmenü ohne Taste, danach Überlauf.
    pub async fn tick(self: &Arc<Self>) {
        let now = Utc::now().timestamp();
        let (stuck, menu_late): (Vec<String>, Vec<String>) = {
            let mut calls = self.calls.lock().await;
            let stuck = calls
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
                    c.back_to_waiting();
                    c.id.clone()
                })
                .collect();
            let late = calls
                .values()
                .filter(|c| {
                    c.phase == Phase::Menu && c.menu_since.is_some_and(|t| now - t >= MENU_TIMEOUT)
                })
                .map(|c| c.id.clone())
                .collect();
            (stuck, late)
        };
        for id in stuck {
            self.resume(&id).await;
        }
        // Keine Taste gedrückt: Vorgabesprache
        for id in menu_late {
            self.cancel_media(&id).await;
            self.proceed(&id).await;
        }

        // in der Combox aufgelegt und keine Aufnahme gekommen
        let silent: Vec<(Call, i64)> = {
            let mut ended = self.ended.lock().await;
            let ids: Vec<String> = ended
                .iter()
                .filter(|(_, (_, t))| now - t >= RECORDING_GRACE)
                .map(|(id, _)| id.clone())
                .collect();
            ids.iter().filter_map(|id| ended.remove(id)).collect()
        };
        for (c, end) in silent {
            if !c.closed {
                self.missed(&c, end).await;
            }
        }

        let a = self.active();
        let due: Vec<(String, String, bool)> = self
            .calls
            .lock()
            .await
            .values()
            .filter(|c| c.phase == Phase::Waiting)
            .filter_map(|c| {
                let q = a.queue(&c.queue)?;
                q.overflow.as_ref()?;
                (now - c.queued >= q.s.overflow_seconds as i64)
                    .then(|| (c.id.clone(), c.queue.clone(), c.voicemail_failed))
            })
            .collect();
        for (id, queue, failed) in due {
            let Some((mut target, label)) = a.queue(&queue).and_then(|q| q.overflow.clone()) else {
                continue;
            };
            if failed && matches!(target, Target::Voicemail(_)) {
                tracing::warn!("Überlauf für {id}: {label} nicht erreicht, stattdessen Combox");
                target = Target::Combox;
            }
            match self.transfer(&id, target, &label).await {
                Ok(()) => self.count(&queue, |s| s.overflow += 1).await,
                Err(e) => tracing::warn!("Überlauf für {id}: {e}"),
            }
        }
    }

    /// Zustand für die Konsole (nur die Warteschlangen, die der Vermittler sieht)
    pub async fn snapshot(&self, access: &Access) -> Value {
        let a = self.active();
        let local = self.cfg.local_now();
        let mut list: Vec<Call> = self
            .calls
            .lock()
            .await
            .values()
            .filter(|c| access.sees(&c.queue))
            .cloned()
            .collect();
        list.sort_by_key(|c| c.arrived);
        let now = Utc::now().timestamp();
        let waiting = list.iter().filter(|c| c.phase == Phase::Waiting).count();
        let longest = list
            .iter()
            .filter(|c| c.phase == Phase::Waiting)
            .map(|c| now - c.arrived)
            .max()
            .unwrap_or(0);
        let (stats, per) = self.stats_for(access).await;
        let queues: Vec<Value> = a
            .queues
            .iter()
            .filter(|q| access.sees(&q.s.id))
            .map(|q| {
                let quick: Vec<Value> = q
                    .s
                    .quick
                    .iter()
                    .zip(q.quick.iter())
                    .map(|(s, (_, label))| json!({ "target": s.target.trim(), "label": label }))
                    .collect();
                json!({
                    "id": q.s.id,
                    "name": q.s.name,
                    "open": q.is_open(&local),
                    "next_change": q.next_change(&local),
                    "number": q.s.number,
                    "groups": q.s.groups,
                    "languages": q.s.languages,
                    "voicemail": q.s.voicemail,
                    "waiting": list.iter().filter(|c| c.queue == q.s.id && c.phase == Phase::Waiting).count(),
                    "overflow_seconds": q.overflow.as_ref().map(|_| q.s.overflow_seconds),
                    "overflow_label": q.overflow.as_ref().map(|o| o.1.clone()),
                    "quick": quick,
                    "stats": per.get(&q.s.id).cloned().unwrap_or_else(|| Stats::new(local.date_naive())),
                })
            })
            .collect();
        // alle Warteschlangen als Ziel zum Weiterleiten (nur Kennung und Name)
        let targets: Vec<Value> = a
            .queues
            .iter()
            .map(|q| json!({ "id": q.s.id, "name": q.s.name }))
            .collect();
        let callbacks: Vec<_> = self
            .callbacks
            .open()
            .await
            .into_iter()
            .filter(|c| access.sees(&c.queue))
            .collect();
        json!({
            "queues": queues,
            "queue_targets": targets,
            "all_queues": access.all,
            "now": now,
            "calls": list,
            "waiting": waiting,
            "longest_wait": longest,
            "stats": stats,
            "callbacks": callbacks,
            "contact_groups": a.settings.contact_groups,
        })
    }
}

/// Startet den Takt für Überlauf, Sprachmenü und Aufräumen
pub fn spawn_ticker(hub: Arc<Hub>) {
    tokio::spawn(async move {
        let mut iv = tokio::time::interval(Duration::from_secs(5));
        let mut n: u64 = 0;
        loop {
            iv.tick().await;
            hub.tick().await;
            // stündlich alte Rückrufe löschen
            if n.is_multiple_of(720) {
                hub.callbacks.cleanup().await;
                hub.history.cleanup().await;
            }
            n += 1;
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
        assert_eq!(
            Target::parse("queue:filiale-2").unwrap(),
            Target::Queue("filiale-2".into())
        );
        assert!(Target::parse("queue:Gross").is_err());
        assert!(Target::parse("queue:").is_err());
        assert_eq!(Target::parse(" combox ").unwrap(), Target::Combox);
        assert_eq!(
            Target::parse("voicemail:AAAAAAAA-bbbb-cccc-dddd-eeeeeeeeeeee").unwrap(),
            Target::Voicemail("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into())
        );
        assert!(Target::parse("voicemail:").is_err());
        assert!(Target::parse("voicemail:+41418701234").is_err());
    }

    fn call(phase: Phase) -> Call {
        Call {
            id: "c1".into(),
            number: "+41418701234".into(),
            name: None,
            arrived: 0,
            known: 0,
            phase,
            queue: "zentrale".into(),
            language: "de".into(),
            transfer_to: None,
            error: None,
            greeted: true,
            closed: false,
            transfer_since: None,
            menu_since: None,
            queued: 0,
            hops: 0,
            voicemail_of: None,
            voicemail_failed: false,
            recorded: false,
        }
    }

    #[test]
    fn ende_eines_gespraechs() {
        assert_eq!(call(Phase::Waiting).ending(), Ending::Missed);
        assert_eq!(call(Phase::Transferring).ending(), Ending::Nothing);
        assert_eq!(call(Phase::Voicemail).ending(), Ending::AwaitRecording);
        let mut c = call(Phase::Voicemail);
        c.recorded = true;
        assert_eq!(c.ending(), Ending::Nothing);
        let mut c = call(Phase::Waiting);
        c.closed = true;
        assert_eq!(c.ending(), Ending::Nothing);
        let mut c = call(Phase::Transferring);
        c.voicemail_of = Some("Voicemail: Anna".into());
        assert_eq!(c.ending(), Ending::ToVoicemail);
        // gescheitert: wartet wieder, der nächste Überlauf geht in die Combox
        c.back_to_waiting();
        assert!(c.voicemail_failed && c.voicemail_of.is_none());
        assert_eq!(c.ending(), Ending::Missed);
        let mut c = call(Phase::Transferring);
        c.back_to_waiting();
        assert!(!c.voicemail_failed);
    }

    #[test]
    fn access_by_groups() {
        use crate::settings::{QueueSettings, Settings};
        const G1: &str = "11111111-1111-1111-1111-111111111111";
        const G2: &str = "22222222-2222-2222-2222-222222222222";
        let q = |id: &str, entry: &str, groups: &[&str]| QueueSettings {
            id: id.into(),
            name: id.into(),
            entry: entry.into(),
            languages: vec!["de".into()],
            always_open: true,
            week: vec![vec![]; 7],
            holidays: vec![],
            overflow_seconds: 60,
            overflow: None,
            closed: None,
            voicemail: false,
            number: String::new(),
            groups: groups.iter().map(|g| g.to_string()).collect(),
            quick: vec![],
        };
        let s = Settings {
            queues: vec![
                q("alle", "", &[]),
                q("bern", "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", &[G1]),
                q("thun", "aaaaaaaa-bbbb-cccc-dddd-ffffffffffff", &[G2]),
            ],
            hold_music: "klavier".into(),
            contact_groups: vec![],
            supervisor_groups: vec!["33333333-3333-3333-3333-333333333333".into()],
        };
        let a = s.activate().unwrap();
        let none = Access::compute(&a, false, &BTreeSet::new());
        assert!(!none.all);
        assert!(none.sees("alle") && !none.sees("bern") && !none.sees("thun"));
        let bern = Access::compute(&a, false, &[G1.to_string()].into());
        assert!(bern.sees("bern") && !bern.sees("thun"));
        let sup = Access::compute(
            &a,
            false,
            &["33333333-3333-3333-3333-333333333333".to_string()].into(),
        );
        assert!(sup.all && sup.sees("thun"));
        assert!(Access::compute(&a, true, &BTreeSet::new()).all);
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

    #[test]
    fn entry_tone_and_menu() {
        let data = json!({
            "targets": [{ "identity": { "applicationInstance": {
                "id": "AAAAAAAA-bbbb-cccc-dddd-eeeeeeeeeeee", "displayName": "Filiale Bern" } } }]
        });
        let (id, name) = entry_of(&data);
        assert_eq!(id, "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
        assert_eq!(name, "Filiale Bern");
        assert_eq!(entry_of(&json!({})).0, "");
        assert_eq!(
            tone_digit(&json!({ "toneInfo": { "tone": "tone2" } })),
            Some(2)
        );
        assert_eq!(
            tone_digit(&json!({ "toneInfo": { "tone": "pound" } })),
            None
        );
        assert_eq!(
            menu_prompts(&["fr".into(), "de".into()]),
            vec!["menu-fr-1", "menu-de-2"]
        );
    }
}
