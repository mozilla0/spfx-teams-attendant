//! Einstellungen der Vermittlung, in der Konsole änderbar (Rolle Vermittlung.Admin).
//!
//! Die Werte aus der .env sind die Vorgabe. Sobald in der Konsole gespeichert wird,
//! gilt die Datei settings.json im Datenverzeichnis.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate, TimeZone};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::calls::Target;
use crate::config::Config;
use crate::hours::Hours;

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
pub struct Settings {
    pub queue_name: String,
    pub always_open: bool,
    /// Mo bis So, je Liste von [von, bis] als «HH:MM»
    pub week: Vec<Vec<[String; 2]>>,
    #[serde(default)]
    pub holidays: Vec<Holiday>,
    pub overflow_seconds: u64,
    #[serde(default)]
    pub overflow: Option<TargetSetting>,
    #[serde(default)]
    pub closed: Option<TargetSetting>,
    /// klavier, arpeggio oder eigene
    pub hold_music: String,
}

/// Geprüfte, direkt nutzbare Form der Einstellungen
#[derive(Clone, Debug)]
pub struct Active {
    pub settings: Settings,
    pub hours: Hours,
    pub holidays: BTreeSet<NaiveDate>,
    pub overflow: Option<(Target, String)>,
    pub closed: Option<(Target, String)>,
    /// Name der Ansage (ohne .wav) für die Wartemusik
    pub hold_prompt: String,
}

fn target(t: &Option<TargetSetting>, what: &str) -> Result<Option<(Target, String)>, String> {
    match t {
        None => Ok(None),
        Some(t) if t.target.trim().is_empty() => Ok(None),
        Some(t) => {
            let parsed = Target::parse(&t.target).map_err(|e| format!("{what}: {e}"))?;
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

impl Settings {
    /// Vorgabe aus der Konfiguration (.env)
    pub fn from_config(cfg: &Config) -> Self {
        let (always_open, week) = cfg.hours.to_week();
        let t = |x: &Option<Target>| {
            x.as_ref().map(|t| TargetSetting {
                target: match t {
                    Target::User(id) => id.clone(),
                    Target::Phone(n) => n.clone(),
                },
                label: String::new(),
            })
        };
        Settings {
            queue_name: cfg.queue_name.clone(),
            always_open,
            week,
            holidays: Vec::new(),
            overflow_seconds: cfg.overflow_seconds,
            overflow: t(&cfg.overflow_target),
            closed: t(&cfg.closed_target),
            hold_music: cfg.hold_music.trim_start_matches("wartemusik-").to_string(),
        }
    }

    /// Prüfen und in die nutzbare Form bringen
    pub fn activate(self) -> Result<Active, String> {
        let name = self.queue_name.trim().to_string();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("Name der Warteschlange: 1 bis 40 Zeichen".into());
        }
        let hours = Hours::from_week(self.always_open, &self.week)?;
        if self.holidays.len() > 100 {
            return Err("Höchstens 100 Feiertage".into());
        }
        let mut holidays = BTreeSet::new();
        for h in &self.holidays {
            let d = NaiveDate::parse_from_str(h.date.trim(), "%Y-%m-%d")
                .map_err(|_| format!("Feiertag «{}»: Datum als JJJJ-MM-TT", h.date))?;
            if h.name.chars().count() > 60 {
                return Err("Name eines Feiertags: höchstens 60 Zeichen".into());
            }
            holidays.insert(d);
        }
        if !(15..=3600).contains(&self.overflow_seconds) {
            return Err("Überlauf: zwischen 15 und 3600 Sekunden".into());
        }
        let hold_prompt = match self.hold_music.as_str() {
            "klavier" => "wartemusik-klavier",
            "arpeggio" => "wartemusik-arpeggio",
            "eigene" => "wartemusik-eigene",
            other => return Err(format!("Wartemusik «{other}» unbekannt")),
        }
        .to_string();
        let overflow = target(&self.overflow, "Überlauf")?;
        let closed = target(&self.closed, "Ausserhalb der Öffnungszeiten")?;
        let mut settings = self;
        settings.queue_name = name;
        Ok(Active {
            settings,
            hours,
            holidays,
            overflow,
            closed,
            hold_prompt,
        })
    }
}

impl Active {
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
}

pub fn path(data_dir: &str) -> PathBuf {
    Path::new(data_dir).join("settings.json")
}

/// Gespeicherte Einstellungen laden, sonst Vorgabe aus der .env
pub fn load(cfg: &Config) -> Active {
    let file = path(&cfg.data_dir);
    if let Ok(text) = std::fs::read_to_string(&file) {
        match serde_json::from_str::<Settings>(&text)
            .map_err(|e| e.to_string())
            .and_then(Settings::activate)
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

/// Für Tests und Anzeige: heute in der Zeitzone
#[allow(dead_code)]
pub fn today(tz: Tz) -> NaiveDate {
    chrono::Utc::now().with_timezone(&tz).date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Settings {
        let mut week = vec![vec![]; 7];
        for d in week.iter_mut().take(5) {
            d.push(["08:00".to_string(), "17:00".to_string()]);
        }
        Settings {
            queue_name: "Zentrale".into(),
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
            hold_music: "klavier".into(),
        }
    }

    #[test]
    fn activates_and_checks_holidays() {
        let a = base().activate().unwrap();
        let tz: Tz = "Europe/Zurich".parse().unwrap();
        let fri = tz.with_ymd_and_hms(2026, 12, 18, 9, 0, 0).unwrap();
        let xmas = tz.with_ymd_and_hms(2026, 12, 25, 9, 0, 0).unwrap();
        assert!(a.is_open(&fri));
        assert!(!a.is_open(&xmas));
        assert_eq!(a.overflow.as_ref().unwrap().1, "+41 41 870 12 34");
        assert_eq!(a.hold_prompt, "wartemusik-klavier");
    }

    #[test]
    fn rejects_invalid() {
        let mut s = base();
        s.holidays[0].date = "25.12.2026".into();
        assert!(s.activate().is_err());
        let mut s = base();
        s.overflow_seconds = 5;
        assert!(s.activate().is_err());
        let mut s = base();
        s.hold_music = "rock".into();
        assert!(s.activate().is_err());
        let mut s = base();
        s.overflow = Some(TargetSetting {
            target: "abc".into(),
            label: "".into(),
        });
        assert!(s.activate().is_err());
        let mut s = base();
        s.queue_name = " ".into();
        assert!(s.activate().is_err());
    }
}
