//! Einstellungen der Vermittlung, in der Konsole änderbar (Rolle Vermittlung.Admin).
//!
//! Es gibt eine oder mehrere Warteschlangen. Jede gehört zu einem Ressourcenkonto
//! (Eingang, Objekt-ID der Anwendungsinstanz) und hat eigene Sprachen, Öffnungszeiten,
//! Feiertage, Überlauf und Verhalten ausserhalb der Öffnungszeiten (Weiterleitung,
//! Combox oder Auflegen). Die Wartemusik gilt für alle.
//!
//! Zugriff: Hat eine Warteschlange Gruppen (Entra ID), sehen und bedienen nur deren
//! Mitglieder sie. Mitglieder der Aufsichtsgruppen und die Rolle Vermittlung.Admin sehen alle.
//! Ein Ziel `queue:<kennung>` schiebt einen Anruf in eine andere Warteschlange.
//!
//! Die Werte aus der .env sind die Vorgabe (eine Warteschlange). Sobald in der Konsole
//! gespeichert wird, gilt die Datei settings.json im Datenverzeichnis. Eine Datei im
//! früheren Format (nur eine Warteschlange) wird beim Laden übernommen.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::calls::Target;
use crate::config::Config;
use crate::fault::Fault;
use crate::hours::Hours;

/// Sprachen der Ansagen
pub const LANGUAGES: [&str; 4] = ["de", "fr", "it", "en"];
/// Höchstzahl Warteschlangen
pub const MAX_QUEUES: usize = 20;
/// Höchstzahl Kontaktgruppen in der Konsole
pub const MAX_CONTACT_GROUPS: usize = 20;
/// Höchstzahl Gruppen pro Warteschlange bzw. Aufsichtsgruppen
pub const MAX_GROUPS: usize = 10;
/// Höchstzahl Schnellziele pro Warteschlange
pub const MAX_QUICK: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Holiday {
    /// JJJJ-MM-TT
    pub date: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TargetSetting {
    /// Benutzer-ID (Teams) oder Nummer im Format +41…
    pub target: String,
    /// Anzeige in der Konsole, z. B. Name des Kontakts
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct QueueSettings {
    /// kurzer Schlüssel, z. B. «zentrale» (a–z, 0–9, -)
    pub id: String,
    pub name: String,
    /// Objekt-ID des Ressourcenkontos; leer = alle Anrufe, die keiner anderen Warteschlange gehören
    #[serde(default)]
    pub entry: String,
    /// Sprachen der Ansagen, die erste ist die Vorgabe; mehr als eine = Sprachmenü
    #[serde(default = "default_languages")]
    pub languages: Vec<String>,
    pub always_open: bool,
    /// Mo bis So, je Liste von [von, bis] als «HH:MM»
    pub week: Vec<Vec<[String; 2]>>,
    #[serde(default)]
    pub holidays: Vec<Holiday>,
    pub overflow_seconds: u64,
    #[serde(default)]
    pub overflow: Option<TargetSetting>,
    /// Ziel ausserhalb der Öffnungszeiten (nach der Ansage)
    #[serde(default)]
    pub closed: Option<TargetSetting>,
    /// Ausserhalb der Öffnungszeiten eine Nachricht aufnehmen (hat Vorrang vor `closed`)
    #[serde(default)]
    pub voicemail: bool,
    /// Nummer zur Anzeige in der Konsole, z. B. «031 000 00 00»
    #[serde(default)]
    pub number: String,
    /// Entra-Gruppen (Objekt-IDs), deren Mitglieder die Warteschlange bedienen; leer = alle
    #[serde(default)]
    pub groups: Vec<String>,
    /// Schnellziele beim Weiterleiten (Benutzer, Nummer oder `queue:<kennung>`)
    #[serde(default)]
    pub quick: Vec<TargetSetting>,
}

/// Chip in der Kontaktliste der Konsole: eine Abteilung oder eine Entra-Gruppe
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ContactGroup {
    /// department oder group
    pub kind: String,
    /// Abteilung (wie im Feld «Abteilung») oder Objekt-ID der Gruppe
    pub value: String,
    /// Beschriftung des Chips
    pub label: String,
}

impl ContactGroup {
    fn check(mut self) -> Result<Self, Fault> {
        self.value = self.value.trim().to_string();
        self.label = self.label.trim().to_string();
        let label_ok = !self.label.is_empty() && self.label.chars().count() <= 40;
        let value_ok = match self.kind.as_str() {
            "department" => !self.value.is_empty() && self.value.chars().count() <= 120,
            "group" => {
                self.value = self.value.to_lowercase();
                crate::entra::is_guid(&self.value)
            }
            _ => false,
        };
        if !label_ok || !value_ok {
            return Err(Fault::with("settings.contact_group", &[&self.label]));
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub queues: Vec<QueueSettings>,
    /// klavier, arpeggio oder eigene
    pub hold_music: String,
    /// Chips der Kontaktliste; leer heisst: die grössten Abteilungen automatisch
    #[serde(default)]
    pub contact_groups: Vec<ContactGroup>,
    /// Entra-Gruppen, deren Mitglieder alle Warteschlangen sehen (z. B. Geschäftsleitung)
    #[serde(default)]
    pub supervisor_groups: Vec<String>,
}

/// Früheres Format (eine Warteschlange), wird beim Laden übernommen
#[derive(Deserialize)]
struct Legacy {
    queue_name: String,
    always_open: bool,
    week: Vec<Vec<[String; 2]>>,
    #[serde(default)]
    holidays: Vec<Holiday>,
    overflow_seconds: u64,
    #[serde(default)]
    overflow: Option<TargetSetting>,
    #[serde(default)]
    closed: Option<TargetSetting>,
    hold_music: String,
    #[serde(default = "default_language")]
    language: String,
}

fn default_language() -> String {
    "de".into()
}

fn default_languages() -> Vec<String> {
    vec![default_language()]
}

/// Sprache aus LANGUAGE der .env (z. B. de-CH → de)
fn language_of(tag: &str) -> String {
    let l = tag.split(['-', '_']).next().unwrap_or("").to_lowercase();
    if LANGUAGES.contains(&l.as_str()) {
        l
    } else {
        default_language()
    }
}

/// Sprache für Weiterleitungen an Nummern (Graph languageId)
pub fn language_id(lang: &str) -> &'static str {
    match lang {
        "fr" => "fr-CH",
        "it" => "it-CH",
        "en" => "en-GB",
        _ => "de-CH",
    }
}

/// Name einer eingebauten Ansage in einer Sprache (Deutsch ohne Zusatz)
pub fn prompt_name(base: &str, lang: &str) -> String {
    match lang {
        "fr" | "it" | "en" => format!("{base}-{lang}"),
        _ => base.to_string(),
    }
}

/// Geprüfte, direkt nutzbare Form einer Warteschlange
#[derive(Clone, Debug)]
pub struct ActiveQueue {
    pub s: QueueSettings,
    pub hours: Hours,
    pub holidays: BTreeSet<NaiveDate>,
    pub overflow: Option<(Target, String)>,
    pub closed: Option<(Target, String)>,
    pub quick: Vec<(Target, String)>,
}

/// Geprüfte, direkt nutzbare Form der Einstellungen
#[derive(Clone, Debug)]
pub struct Active {
    pub settings: Settings,
    pub queues: Vec<ActiveQueue>,
    /// Name der Ansage (ohne .wav) für die Wartemusik
    pub hold_prompt: String,
}

fn target(
    t: &Option<TargetSetting>,
    code: &'static str,
) -> Result<Option<(Target, String)>, Fault> {
    match t {
        None => Ok(None),
        Some(t) if t.target.trim().is_empty() => Ok(None),
        Some(t) => {
            let parsed = Target::parse(&t.target).map_err(|_| Fault::with(code, &[&t.target]))?;
            let label: String = t
                .label
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect();
            let label = if label.trim().is_empty() {
                t.target.trim().to_string()
            } else {
                label
            };
            Ok(Some((parsed, label)))
        }
    }
}

/// Liste von Gruppen-IDs prüfen und vereinheitlichen
fn groups(list: &[String], code: &'static str, name: &str) -> Result<Vec<String>, Fault> {
    if list.len() > MAX_GROUPS {
        return Err(Fault::with(code, &[&name]));
    }
    let mut out: Vec<String> = Vec::new();
    for g in list {
        let g = g.trim().to_lowercase();
        if !crate::entra::is_guid(&g) {
            return Err(Fault::with(code, &[&name]));
        }
        if !out.contains(&g) {
            out.push(g);
        }
    }
    Ok(out)
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 30
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl QueueSettings {
    fn activate(mut self) -> Result<ActiveQueue, Fault> {
        let name = self.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(Fault::new("settings.queue_name"));
        }
        if !valid_id(&self.id) {
            return Err(Fault::with("settings.queue_id", &[&self.id]));
        }
        self.entry = self.entry.trim().to_lowercase();
        if !self.entry.is_empty() && !crate::entra::is_guid(&self.entry) {
            return Err(Fault::with("settings.entry", &[&name]));
        }
        if self.languages.is_empty() || self.languages.len() > LANGUAGES.len() {
            return Err(Fault::with("settings.languages", &[&name]));
        }
        let mut seen = BTreeSet::new();
        for l in &self.languages {
            if !LANGUAGES.contains(&l.as_str()) {
                return Err(Fault::with("settings.language", &[l]));
            }
            if !seen.insert(l.clone()) {
                return Err(Fault::with("settings.languages", &[&name]));
            }
        }
        let hours = Hours::from_week(self.always_open, &self.week)?;
        if self.holidays.len() > 100 {
            return Err(Fault::new("settings.holidays_max"));
        }
        let mut holidays = BTreeSet::new();
        for h in &self.holidays {
            let d = NaiveDate::parse_from_str(h.date.trim(), "%Y-%m-%d")
                .map_err(|_| Fault::with("settings.holiday_date", &[&h.date]))?;
            if h.name.chars().count() > 60 {
                return Err(Fault::new("settings.holiday_name"));
            }
            holidays.insert(d);
        }
        if !(15..=3600).contains(&self.overflow_seconds) {
            return Err(Fault::new("settings.overflow_range"));
        }
        let overflow = target(&self.overflow, "settings.overflow_target")?;
        let closed = target(&self.closed, "settings.closed_target")?;
        // für die Combox ausserhalb der Öffnungszeiten gibt es `voicemail`
        if matches!(closed, Some((Target::Combox, _))) {
            return Err(Fault::with("settings.closed_target", &[&"combox"]));
        }
        self.number = self.number.trim().to_string();
        if self.number.chars().count() > 30 || self.number.chars().any(char::is_control) {
            return Err(Fault::with("settings.number", &[&name]));
        }
        self.groups = groups(&self.groups, "settings.queue_groups", &name)?;
        if self.quick.len() > MAX_QUICK {
            return Err(Fault::with("settings.quick", &[&name]));
        }
        let mut quick = Vec::new();
        for t in &self.quick {
            match target(&Some(t.clone()), "settings.quick_target")? {
                Some(x) => quick.push(x),
                None => return Err(Fault::with("settings.quick_target", &[&""])),
            }
        }
        self.name = name;
        Ok(ActiveQueue {
            s: self,
            hours,
            holidays,
            overflow,
            closed,
            quick,
        })
    }
}

impl Settings {
    /// Vorgabe aus der Konfiguration (.env): eine Warteschlange für alle Anrufe
    pub fn from_config(cfg: &Config) -> Self {
        let (always_open, week) = cfg.hours.to_week();
        let t = |x: &Option<Target>| {
            x.as_ref().map(|t| TargetSetting {
                target: match t {
                    Target::User(id) => id.clone(),
                    Target::Phone(n) => n.clone(),
                    Target::Queue(q) => format!("queue:{q}"),
                    Target::Voicemail(id) => format!("voicemail:{id}"),
                    Target::Combox => "combox".into(),
                },
                label: String::new(),
            })
        };
        Settings {
            queues: vec![QueueSettings {
                id: "zentrale".into(),
                name: cfg.queue_name.clone(),
                entry: String::new(),
                languages: vec![language_of(&cfg.language)],
                always_open,
                week,
                holidays: Vec::new(),
                overflow_seconds: cfg.overflow_seconds,
                overflow: t(&cfg.overflow_target),
                closed: t(&cfg.closed_target),
                voicemail: false,
                number: String::new(),
                groups: Vec::new(),
                quick: Vec::new(),
            }],
            hold_music: cfg.hold_music.trim_start_matches("wartemusik-").to_string(),
            contact_groups: Vec::new(),
            supervisor_groups: Vec::new(),
        }
    }

    /// Gespeicherte Datei lesen, auch im früheren Format
    pub fn from_json(v: Value) -> Result<Self, String> {
        if v.get("queues").is_some() {
            return serde_json::from_value(v).map_err(|e| e.to_string());
        }
        let l: Legacy = serde_json::from_value(v).map_err(|e| e.to_string())?;
        Ok(Settings {
            queues: vec![QueueSettings {
                id: "zentrale".into(),
                name: l.queue_name,
                entry: String::new(),
                languages: vec![l.language],
                always_open: l.always_open,
                week: l.week,
                holidays: l.holidays,
                overflow_seconds: l.overflow_seconds,
                overflow: l.overflow,
                closed: l.closed,
                voicemail: false,
                number: String::new(),
                groups: Vec::new(),
                quick: Vec::new(),
            }],
            hold_music: l.hold_music,
            contact_groups: Vec::new(),
            supervisor_groups: Vec::new(),
        })
    }

    /// Prüfen und in die nutzbare Form bringen
    pub fn activate(self) -> Result<Active, Fault> {
        if self.queues.is_empty() || self.queues.len() > MAX_QUEUES {
            return Err(Fault::new("settings.queues_count"));
        }
        let mut ids = BTreeSet::new();
        let mut entries = BTreeSet::new();
        let mut queues = Vec::new();
        for q in self.queues.clone() {
            let a = q.activate()?;
            if !ids.insert(a.s.id.clone()) {
                return Err(Fault::with("settings.queue_dup", &[&a.s.id]));
            }
            if !entries.insert(a.s.entry.clone()) {
                return Err(Fault::with("settings.entry_dup", &[&a.s.name]));
            }
            queues.push(a);
        }
        // Ziele in andere Warteschlangen: Kennung muss es geben, nicht die eigene
        for q in &queues {
            let all = q
                .overflow
                .iter()
                .chain(q.closed.iter())
                .chain(q.quick.iter());
            for (t, _) in all {
                if let Target::Queue(id) = t {
                    if *id == q.s.id || !ids.contains(id) {
                        return Err(Fault::with("settings.queue_target", &[&q.s.name, id]));
                    }
                }
            }
        }
        let supervisor_groups = groups(&self.supervisor_groups, "settings.supervisor_groups", "")?;
        let hold_prompt = match self.hold_music.as_str() {
            "klavier" => "wartemusik-klavier",
            "arpeggio" => "wartemusik-arpeggio",
            "eigene" => "wartemusik-eigene",
            other => return Err(Fault::with("settings.hold_music", &[&other])),
        }
        .to_string();
        if self.contact_groups.len() > MAX_CONTACT_GROUPS {
            return Err(Fault::new("settings.contact_groups_max"));
        }
        let mut contact_groups = Vec::new();
        let mut seen = BTreeSet::new();
        for g in self.contact_groups.clone() {
            let g = g.check()?;
            if !seen.insert((g.kind.clone(), g.value.to_lowercase())) {
                return Err(Fault::with("settings.contact_group_dup", &[&g.label]));
            }
            contact_groups.push(g);
        }
        let mut settings = self;
        settings.queues = queues.iter().map(|q| q.s.clone()).collect();
        settings.contact_groups = contact_groups;
        settings.supervisor_groups = supervisor_groups;
        Ok(Active {
            settings,
            queues,
            hold_prompt,
        })
    }
}

impl ActiveQueue {
    /// Geöffnet zu dieser Zeit (Feiertage sind geschlossen)
    pub fn is_open<T: TimeZone>(&self, now: &chrono::DateTime<T>) -> bool
    where
        chrono::DateTime<T>: Datelike + chrono::Timelike,
    {
        if self.holidays.contains(&now.date_naive()) {
            return false;
        }
        self.hours.is_open(now)
    }

    /// Nächster Wechsel zwischen offen und geschlossen (Unix-Sekunden), höchstens 8 Tage voraus
    pub fn next_change<T: TimeZone>(&self, now: &chrono::DateTime<T>) -> Option<i64>
    where
        chrono::DateTime<T>: Datelike + chrono::Timelike,
    {
        if self.s.always_open && self.holidays.is_empty() {
            return None;
        }
        use chrono::Timelike;
        let open = self.is_open(now);
        let mut t = now.clone() + chrono::Duration::seconds(60 - now.second() as i64);
        for _ in 0..(8 * 24 * 60) {
            if self.is_open(&t) != open {
                return Some(t.timestamp());
            }
            t += chrono::Duration::minutes(1);
        }
        None
    }

    /// Vorgabesprache
    pub fn language(&self) -> &str {
        self.s.languages.first().map(String::as_str).unwrap_or("de")
    }
}

impl Active {
    /// Warteschlange für einen Eingang (Objekt-ID des Ressourcenkontos)
    pub fn queue_for(&self, entry: &str) -> &ActiveQueue {
        self.queues
            .iter()
            .find(|q| !q.s.entry.is_empty() && q.s.entry.eq_ignore_ascii_case(entry))
            .or_else(|| self.queues.iter().find(|q| q.s.entry.is_empty()))
            .unwrap_or(&self.queues[0])
    }

    pub fn queue(&self, id: &str) -> Option<&ActiveQueue> {
        self.queues.iter().find(|q| q.s.id == id)
    }
}

pub fn path(data_dir: &str) -> PathBuf {
    Path::new(data_dir).join("settings.json")
}

/// Gespeicherte Einstellungen laden, sonst Vorgabe aus der .env
pub fn load(cfg: &Config) -> Active {
    let file = path(&cfg.data_dir);
    if let Ok(text) = std::fs::read_to_string(&file) {
        match serde_json::from_str::<Value>(&text)
            .map_err(|e| e.to_string())
            .and_then(Settings::from_json)
            .and_then(|s| s.activate().map_err(|f| f.german()))
        {
            Ok(a) => return a,
            Err(e) => tracing::warn!("{} ungültig, nehme Vorgabe aus .env: {e}", file.display()),
        }
    }
    Settings::from_config(cfg)
        .activate()
        .expect("Vorgabe aus der Konfiguration ist bereits geprüft")
}

pub async fn save(data_dir: &str, s: &Settings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    crate::audio::store(&path(data_dir), text.as_bytes())
        .await
        .map_err(|e| format!("Einstellungen nicht speicherbar ({data_dir}): {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Tz;

    fn queue(id: &str, entry: &str) -> QueueSettings {
        let mut week = vec![vec![]; 7];
        for d in week.iter_mut().take(5) {
            d.push(["08:00".to_string(), "17:00".to_string()]);
        }
        QueueSettings {
            id: id.into(),
            name: "Zentrale".into(),
            entry: entry.into(),
            languages: vec!["de".into()],
            always_open: false,
            week,
            holidays: vec![Holiday {
                date: "2026-12-25".into(),
                name: "Weihnachten".into(),
            }],
            overflow_seconds: 60,
            overflow: Some(TargetSetting {
                target: "+41 41 870 12 34".into(),
                label: "".into(),
            }),
            closed: None,
            voicemail: false,
            number: String::new(),
            groups: Vec::new(),
            quick: Vec::new(),
        }
    }

    fn base() -> Settings {
        Settings {
            queues: vec![queue("zentrale", "")],
            hold_music: "klavier".into(),
            contact_groups: Vec::new(),
            supervisor_groups: Vec::new(),
        }
    }

    #[test]
    fn groups_quick_and_queue_targets() {
        let mut s = base();
        let mut b = queue("bern", RA);
        b.groups = vec![RA.to_uppercase(), RA.into()];
        b.number = " 031 000 00 00 ".into();
        b.quick = vec![
            TargetSetting {
                target: "queue:zentrale".into(),
                label: "Zentrale".into(),
            },
            TargetSetting {
                target: "+41 31 000 00 01".into(),
                label: "".into(),
            },
        ];
        b.overflow = Some(TargetSetting {
            target: "queue:zentrale".into(),
            label: "".into(),
        });
        s.queues.push(b);
        s.supervisor_groups = vec![RA.into()];
        let a = s.clone().activate().unwrap();
        let q = a.queue("bern").unwrap();
        assert_eq!(q.s.groups, vec![RA.to_string()]);
        assert_eq!(q.s.number, "031 000 00 00");
        assert_eq!(q.quick.len(), 2);
        assert_eq!(
            q.overflow.as_ref().unwrap().0,
            Target::Queue("zentrale".into())
        );

        let mut bad = s.clone();
        bad.queues[1].overflow = Some(TargetSetting {
            target: "queue:bern".into(),
            label: "".into(),
        });
        assert_eq!(bad.activate().unwrap_err().code, "settings.queue_target");
        let mut bad = s.clone();
        bad.queues[1].quick[0].target = "queue:fehlt".into();
        assert_eq!(bad.activate().unwrap_err().code, "settings.queue_target");
        let mut bad = s.clone();
        bad.queues[1].groups = vec!["kein-guid".into()];
        assert_eq!(bad.activate().unwrap_err().code, "settings.queue_groups");
        let mut bad = s.clone();
        bad.supervisor_groups = vec!["x".into()];
        assert_eq!(
            bad.activate().unwrap_err().code,
            "settings.supervisor_groups"
        );
        let mut bad = s;
        bad.queues[1].quick = (0..9)
            .map(|_| TargetSetting {
                target: "+41310000001".into(),
                label: "".into(),
            })
            .collect();
        assert_eq!(bad.activate().unwrap_err().code, "settings.quick");
    }

    #[test]
    fn next_change_of_hours() {
        let a = base().activate().unwrap();
        let q = &a.queues[0];
        let tz: Tz = "Europe/Zurich".parse().unwrap();
        // Montag, 21.12.2026, 10:00 → offen bis 17:00
        let mon = tz.with_ymd_and_hms(2026, 12, 21, 10, 0, 0).unwrap();
        let next = q.next_change(&mon).unwrap();
        assert_eq!(
            next,
            tz.with_ymd_and_hms(2026, 12, 21, 17, 0, 0)
                .unwrap()
                .timestamp()
        );
        // Freitag, 25.12.2026 ist Feiertag → geschlossen bis Montag 08:00
        let fri = tz.with_ymd_and_hms(2026, 12, 25, 9, 0, 0).unwrap();
        let next = q.next_change(&fri).unwrap();
        assert_eq!(
            next,
            tz.with_ymd_and_hms(2026, 12, 28, 8, 0, 0)
                .unwrap()
                .timestamp()
        );
    }

    fn group(kind: &str, value: &str, label: &str) -> ContactGroup {
        ContactGroup {
            kind: kind.into(),
            value: value.into(),
            label: label.into(),
        }
    }

    #[test]
    fn checks_contact_groups() {
        let mut s = base();
        s.contact_groups = vec![
            group("department", " Support ", "Support"),
            group("group", "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE", "Empfang"),
        ];
        let a = s.clone().activate().unwrap();
        assert_eq!(a.settings.contact_groups[0].value, "Support");
        assert_eq!(a.settings.contact_groups[1].value, RA);

        let mut bad = s.clone();
        bad.contact_groups
            .push(group("group", "kein-guid", "Technik"));
        assert_eq!(bad.activate().unwrap_err().code, "settings.contact_group");

        let mut bad = s.clone();
        bad.contact_groups.push(group("team", "x", "x"));
        assert_eq!(bad.activate().unwrap_err().code, "settings.contact_group");

        let mut bad = s.clone();
        bad.contact_groups
            .push(group("department", "support", "Nochmals"));
        assert_eq!(
            bad.activate().unwrap_err().code,
            "settings.contact_group_dup"
        );

        let mut bad = s;
        bad.contact_groups = (0..21)
            .map(|i| group("department", &format!("A{i}"), "A"))
            .collect();
        assert_eq!(
            bad.activate().unwrap_err().code,
            "settings.contact_groups_max"
        );
    }

    const RA: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

    #[test]
    fn activates_and_checks_holidays() {
        let a = base().activate().unwrap();
        let q = &a.queues[0];
        let tz: Tz = "Europe/Zurich".parse().unwrap();
        let fri = tz.with_ymd_and_hms(2026, 12, 18, 9, 0, 0).unwrap();
        let xmas = tz.with_ymd_and_hms(2026, 12, 25, 9, 0, 0).unwrap();
        assert!(q.is_open(&fri));
        assert!(!q.is_open(&xmas));
        assert_eq!(q.overflow.as_ref().unwrap().1, "+41 41 870 12 34");
        assert_eq!(a.hold_prompt, "wartemusik-klavier");
    }

    #[test]
    fn combox_and_voicemail_as_overflow() {
        let t = |target: &str| {
            Some(TargetSetting {
                target: target.into(),
                label: "".into(),
            })
        };
        let mut s = base();
        s.queues[0].overflow = t("combox");
        let a = s.clone().activate().unwrap();
        assert_eq!(a.queues[0].overflow.as_ref().unwrap().0, Target::Combox);
        s.queues[0].overflow = t(&format!("voicemail:{RA}"));
        let a = s.clone().activate().unwrap();
        assert_eq!(
            a.queues[0].overflow.as_ref().unwrap().0,
            Target::Voicemail(RA.into())
        );
        s.queues[0].overflow = t("voicemail:");
        assert_eq!(
            s.clone().activate().unwrap_err().code,
            "settings.overflow_target"
        );
        s.queues[0].overflow = None;
        s.queues[0].closed = t(&format!("voicemail:{RA}"));
        let a = s.clone().activate().unwrap();
        assert_eq!(
            a.queues[0].closed.as_ref().unwrap().0,
            Target::Voicemail(RA.into())
        );
        s.queues[0].closed = t("combox");
        assert_eq!(s.activate().unwrap_err().code, "settings.closed_target");
    }

    #[test]
    fn rejects_invalid() {
        let mut s = base();
        s.queues[0].holidays[0].date = "25.12.2026".into();
        assert!(s.activate().is_err());
        let mut s = base();
        s.queues[0].overflow_seconds = 5;
        assert!(s.activate().is_err());
        let mut s = base();
        s.hold_music = "rock".into();
        assert!(s.activate().is_err());
        let mut s = base();
        s.queues[0].overflow = Some(TargetSetting {
            target: "abc".into(),
            label: "".into(),
        });
        assert!(s.activate().is_err());
        let mut s = base();
        s.queues[0].name = " ".into();
        assert_eq!(s.activate().unwrap_err().code, "settings.queue_name");
        let mut s = base();
        s.queues[0].languages = vec!["es".into()];
        assert_eq!(s.activate().unwrap_err().code, "settings.language");
        let mut s = base();
        s.queues[0].languages = vec!["de".into(), "de".into()];
        assert_eq!(s.activate().unwrap_err().code, "settings.languages");
        let mut s = base();
        s.queues[0].id = "Zentrale!".into();
        assert_eq!(s.activate().unwrap_err().code, "settings.queue_id");
        let mut s = base();
        s.queues[0].entry = "kein-guid".into();
        assert_eq!(s.activate().unwrap_err().code, "settings.entry");
        let mut s = base();
        s.queues = vec![];
        assert_eq!(s.activate().unwrap_err().code, "settings.queues_count");
    }

    #[test]
    fn several_queues_by_entry() {
        let mut s = base();
        let mut fil = queue("filiale-bern", RA);
        fil.name = "Filiale Bern".into();
        fil.languages = vec!["fr".into(), "de".into()];
        s.queues.push(fil);
        let a = s.clone().activate().unwrap();
        assert_eq!(a.queue_for(&RA.to_uppercase()).s.id, "filiale-bern");
        assert_eq!(a.queue_for(RA).language(), "fr");
        assert_eq!(
            a.queue_for("11111111-2222-3333-4444-555555555555").s.id,
            "zentrale"
        );
        // doppelte Kennung und doppelter Eingang
        let mut d = s.clone();
        d.queues[1].id = "zentrale".into();
        assert_eq!(d.activate().unwrap_err().code, "settings.queue_dup");
        let mut d = s;
        d.queues[1].entry = String::new();
        assert_eq!(d.activate().unwrap_err().code, "settings.entry_dup");
    }

    #[test]
    fn reads_legacy_format() {
        let v = serde_json::json!({
            "queue_name": "Empfang", "always_open": true, "week": [[],[],[],[],[],[],[]],
            "holidays": [], "overflow_seconds": 90, "overflow": null, "closed": null,
            "hold_music": "arpeggio", "language": "it"
        });
        let s = Settings::from_json(v).unwrap();
        assert_eq!(s.queues.len(), 1);
        assert_eq!(s.queues[0].name, "Empfang");
        assert_eq!(s.queues[0].languages, vec!["it"]);
        assert_eq!(s.hold_music, "arpeggio");
        assert!(s.activate().is_ok());
    }

    #[test]
    fn prompt_names_and_languages() {
        assert_eq!(prompt_name("begruessung", "de"), "begruessung");
        assert_eq!(prompt_name("begruessung", "fr"), "begruessung-fr");
        assert_eq!(language_id("it"), "it-CH");
        assert_eq!(language_of("it-CH"), "it");
        assert_eq!(language_of("es-ES"), "de");
    }
}
