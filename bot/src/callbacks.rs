//! Rückrufliste: Anrufer, die in der Warteschlange aufgelegt haben, und Nachrichten
//! aus der Combox. Gespeichert im Datenverzeichnis (callbacks.json, Nachrichten unter
//! voicemail/), Einträge und Aufnahmen werden nach 30 Tagen gelöscht.

use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

/// Aufbewahrung in Tagen
pub const KEEP_DAYS: i64 = 30;
/// Höchstzahl Einträge
const MAX_ENTRIES: usize = 2000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// in der Warteschlange aufgelegt
    Abandoned,
    /// Nachricht in der Combox
    Voicemail,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Callback {
    pub id: String,
    /// Unix-Sekunden
    pub time: i64,
    pub number: String,
    #[serde(default)]
    pub name: Option<String>,
    pub queue: String,
    pub kind: Kind,
    /// Wartezeit vor dem Auflegen in Sekunden
    #[serde(default)]
    pub waited: i64,
    /// an dieses Ziel übergeben (z. B. Voicemail eines Teams-Benutzers)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarded: Option<String>,
    /// Länge der Nachricht in Sekunden
    #[serde(default)]
    pub seconds: Option<f64>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub done_by: Option<String>,
    #[serde(default)]
    pub done_at: Option<i64>,
}

pub struct Store {
    dir: PathBuf,
    items: Mutex<Vec<Callback>>,
}

impl Store {
    pub fn load(data_dir: &str) -> Self {
        let dir = PathBuf::from(data_dir);
        let items = std::fs::read_to_string(dir.join("callbacks.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            dir,
            items: Mutex::new(items),
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("callbacks.json")
    }

    /// Ablage einer Nachricht
    pub fn audio_path(&self, id: &str) -> Option<PathBuf> {
        uuid::Uuid::parse_str(id)
            .ok()
            .map(|u| self.dir.join("voicemail").join(format!("{u}.wav")))
    }

    async fn save(&self, items: &[Callback]) {
        match serde_json::to_vec_pretty(items) {
            Ok(b) => {
                if let Err(e) = crate::audio::store(&self.file(), &b).await {
                    tracing::warn!("Rückrufliste nicht speicherbar: {e}");
                }
            }
            Err(e) => tracing::warn!("Rückrufliste: {e}"),
        }
    }

    /// Neuen Eintrag anlegen; liefert die ID
    pub async fn add(
        &self,
        number: &str,
        name: Option<String>,
        queue: &str,
        kind: Kind,
        waited: i64,
        audio: Option<(&[u8], f64)>,
    ) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let mut seconds = None;
        if let Some((data, secs)) = audio {
            if let Some(p) = self.audio_path(&id) {
                match crate::audio::store(&p, data).await {
                    Ok(()) => seconds = Some(secs),
                    Err(e) => tracing::warn!("Nachricht nicht speicherbar: {e}"),
                }
            }
        }
        let entry = Callback {
            id: id.clone(),
            time: Utc::now().timestamp(),
            number: number.to_string(),
            name,
            queue: queue.to_string(),
            kind,
            waited,
            forwarded: None,
            seconds,
            done: false,
            done_by: None,
            done_at: None,
        };
        self.push(entry).await;
        id
    }

    /// Anrufer, der nach der Wartezeit an eine Teams-Voicemail ging
    pub async fn add_forwarded(
        &self,
        number: &str,
        name: Option<String>,
        queue: &str,
        waited: i64,
        to: &str,
    ) {
        self.push(Callback {
            id: uuid::Uuid::new_v4().to_string(),
            time: Utc::now().timestamp(),
            number: number.to_string(),
            name,
            queue: queue.to_string(),
            kind: Kind::Abandoned,
            waited,
            forwarded: Some(to.to_string()),
            seconds: None,
            done: false,
            done_by: None,
            done_at: None,
        })
        .await;
    }

    async fn push(&self, entry: Callback) {
        let mut items = self.items.lock().await;
        items.push(entry);
        let excess = items.len().saturating_sub(MAX_ENTRIES);
        if excess > 0 {
            let removed: Vec<Callback> = items.drain(..excess).collect();
            self.remove_audio(&removed).await;
        }
        self.save(&items).await;
    }

    /// Als erledigt markieren
    pub async fn done(&self, id: &str, by: &str) -> bool {
        let mut items = self.items.lock().await;
        let Some(c) = items.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        c.done = true;
        c.done_by = Some(by.to_string());
        c.done_at = Some(Utc::now().timestamp());
        self.save(&items).await;
        true
    }

    /// Offene Einträge einer Nummer erledigen (Anrufer wurde inzwischen verbunden)
    pub async fn resolve_number(&self, number: &str) {
        if number.is_empty() {
            return;
        }
        let mut items = self.items.lock().await;
        let mut changed = false;
        for c in items.iter_mut().filter(|c| !c.done && c.number == number) {
            c.done = true;
            c.done_by = Some("auto".into());
            c.done_at = Some(Utc::now().timestamp());
            changed = true;
        }
        if changed {
            self.save(&items).await;
        }
    }

    /// Offene Einträge, neueste zuerst
    pub async fn open(&self) -> Vec<Callback> {
        let mut v: Vec<Callback> = self
            .items
            .lock()
            .await
            .iter()
            .filter(|c| !c.done)
            .cloned()
            .collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.time));
        v
    }

    pub async fn get(&self, id: &str) -> Option<Callback> {
        self.items.lock().await.iter().find(|c| c.id == id).cloned()
    }

    async fn remove_audio(&self, list: &[Callback]) {
        for c in list.iter().filter(|c| c.kind == Kind::Voicemail) {
            if let Some(p) = self.audio_path(&c.id) {
                let _ = tokio::fs::remove_file(p).await;
            }
        }
    }

    /// Alte Einträge und Aufnahmen löschen
    pub async fn cleanup(&self) {
        let limit = Utc::now().timestamp() - KEEP_DAYS * 86_400;
        let mut items = self.items.lock().await;
        let (old, keep): (Vec<Callback>, Vec<Callback>) =
            items.drain(..).partition(|c| c.time < limit);
        *items = keep;
        if !old.is_empty() {
            self.remove_audio(&old).await;
            self.save(&items).await;
            tracing::info!("Rückrufliste: {} alte Einträge gelöscht", old.len());
        }
    }
}

/// Länge einer WAV-Datei (beliebiges PCM) in Sekunden
pub fn wav_length(data: &[u8]) -> f64 {
    crate::audio::wav_seconds(data).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn add_done_resolve_cleanup() {
        let dir = std::env::temp_dir().join(format!("cb-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Store::load(dir.to_str().unwrap());
        let a = s
            .add("+41791234567", None, "zentrale", Kind::Abandoned, 42, None)
            .await;
        let b = s
            .add(
                "+41790000000",
                Some("Anna".into()),
                "zentrale",
                Kind::Voicemail,
                0,
                Some((b"RIFF", 3.0)),
            )
            .await;
        assert_eq!(s.open().await.len(), 2);
        assert!(s.audio_path(&b).unwrap().exists());
        assert!(s.done(&a, "anna@example.ch").await);
        assert_eq!(s.open().await.len(), 1);
        s.resolve_number("+41790000000").await;
        assert!(s.open().await.is_empty());
        assert_eq!(s.get(&b).await.unwrap().done_by.as_deref(), Some("auto"));
        // neu laden
        let s2 = Store::load(dir.to_str().unwrap());
        assert!(s2.get(&a).await.unwrap().done);
        // alt machen und aufräumen
        {
            let mut items = s2.items.lock().await;
            for c in items.iter_mut() {
                c.time -= (KEEP_DAYS + 1) * 86_400;
            }
        }
        s2.cleanup().await;
        assert!(s2.get(&a).await.is_none());
        assert!(!s2.audio_path(&b).unwrap().exists());
        assert!(s.audio_path("../../etc/passwd").is_none());
        s2.add_forwarded("+41790000001", None, "zentrale", 60, "Voicemail: Anna")
            .await;
        let s3 = Store::load(dir.to_str().unwrap());
        assert_eq!(
            s3.open().await[0].forwarded.as_deref(),
            Some("Voicemail: Anna")
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
