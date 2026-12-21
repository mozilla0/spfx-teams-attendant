//! Frühere Anrufe pro Nummer, damit die Konsole «bekannte Nummer» zeigen kann.
//!
//! Gespeichert wird nur ein Hash der Nummer (SHA-256) mit den Zeitpunkten der Anrufe
//! der letzten 30 Tage, in `history.json` im Datenverzeichnis.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::Utc;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

/// Aufbewahrung in Tagen
pub const KEEP_DAYS: i64 = 30;
/// Höchstens so viele Zeitpunkte pro Nummer
const MAX_PER_NUMBER: usize = 50;

pub struct History {
    file: PathBuf,
    map: Mutex<HashMap<String, Vec<i64>>>,
}

fn key(number: &str) -> String {
    let digest = Sha256::digest(number.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

impl History {
    pub fn load(data_dir: &str) -> Self {
        let file = Path::new(data_dir).join("history.json");
        let map = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            file,
            map: Mutex::new(map),
        }
    }

    /// Anruf vermerken; Ergebnis: Anzahl früherer Anrufe in den letzten 30 Tagen
    pub async fn record(&self, number: &str) -> u32 {
        if number.is_empty() {
            return 0;
        }
        let now = Utc::now().timestamp();
        let limit = now - KEEP_DAYS * 86_400;
        let mut map = self.map.lock().await;
        let list = map.entry(key(number)).or_default();
        list.retain(|t| *t >= limit);
        let before = list.len() as u32;
        list.push(now);
        if list.len() > MAX_PER_NUMBER {
            let cut = list.len() - MAX_PER_NUMBER;
            list.drain(..cut);
        }
        self.save(&map).await;
        before
    }

    /// Einträge älter als 30 Tage entfernen
    pub async fn cleanup(&self) {
        let limit = Utc::now().timestamp() - KEEP_DAYS * 86_400;
        let mut map = self.map.lock().await;
        map.retain(|_, list| {
            list.retain(|t| *t >= limit);
            !list.is_empty()
        });
        self.save(&map).await;
    }

    async fn save(&self, map: &HashMap<String, Vec<i64>>) {
        let Ok(text) = serde_json::to_string(map) else {
            return;
        };
        if let Err(e) = crate::audio::store(&self.file, text.as_bytes()).await {
            tracing::warn!("Anrufverlauf nicht gespeichert: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn counts_earlier_calls_without_plain_numbers() {
        let dir = std::env::temp_dir().join(format!("hist-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let h = History::load(dir.to_str().unwrap());
        assert_eq!(h.record("+41310000001").await, 0);
        assert_eq!(h.record("+41310000001").await, 1);
        assert_eq!(h.record("+41310000002").await, 0);
        assert_eq!(h.record("").await, 0);
        let text = std::fs::read_to_string(dir.join("history.json")).unwrap();
        assert!(!text.contains("41310000001"));
        let again = History::load(dir.to_str().unwrap());
        assert_eq!(again.record("+41310000001").await, 2);
        std::fs::remove_dir_all(&dir).ok();
    }
}
