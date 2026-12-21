//! Fehler mit festem Code für die Konsole.
//!
//! Die Konsole übersetzt den Code in die Sprache des Benutzers (Deutsch, Englisch,
//! Französisch, Italienisch). Die deutsche Meldung steht im Log und dient als Rückfall.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    /// Schlüssel für die Übersetzung, z. B. `settings.overflow_range`
    pub code: &'static str,
    /// Werte für Platzhalter in der Übersetzung ({0}, {1} …)
    pub args: Vec<String>,
}

impl Fault {
    pub fn new(code: &'static str) -> Self {
        Self {
            code,
            args: Vec::new(),
        }
    }

    pub fn with(code: &'static str, args: &[&dyn fmt::Display]) -> Self {
        Self {
            code,
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn arg(&self, i: usize) -> &str {
        self.args.get(i).map(String::as_str).unwrap_or("")
    }

    /// Deutsche Meldung (Log und Rückfall)
    pub fn german(&self) -> String {
        let a = |i| self.arg(i);
        match self.code {
            "auth.token" => format!("Token abgelehnt: {}", a(0)),
            "auth.tenant" => "Konto gehört nicht zum erlaubten Tenant".into(),
            "auth.user" => "Token ohne Benutzer-ID".into(),
            "auth.scope" => "Zugriffstoken ohne Scope «access»".into(),
            "auth.mfa" => format!(
                "Anmeldung ohne MFA ist nicht erlaubt (Methoden im Token: {})",
                a(0)
            ),
            "auth.role" => {
                "Keine Berechtigung (Rolle Vermittlung.Operator oder Vermittlung.Admin fehlt)"
                    .into()
            }
            "auth.admin" => "Einstellungen nur mit der Rolle Vermittlung.Admin".into(),
            "call.gone" => "Gespräch nicht mehr vorhanden".into(),
            "call.busy" => "Gespräch wird bereits weitergeleitet".into(),
            "call.connecting" => "Gespräch wird noch aufgebaut".into(),
            "call.graph" => format!("Microsoft Graph: {}", a(0)),
            "call.forbidden" => "Kein Zugriff auf diese Warteschlange".into(),
            "call.not_waiting" => "Nur ein wartender Anruf ist möglich".into(),
            "call.loop" => "Anruf wurde schon zu oft verschoben".into(),
            "target.queue" => format!("Warteschlange «{}» gibt es nicht oder ist dieselbe", a(0)),
            "target.invalid" => format!(
                "«{}» ist weder eine Benutzer-ID noch eine Nummer im Format +41…",
                a(0)
            ),
            "settings.queue_name" => "Name der Warteschlange: 1 bis 40 Zeichen".into(),
            "settings.holidays_max" => "Höchstens 100 Feiertage".into(),
            "settings.holiday_date" => format!("Feiertag «{}»: Datum als JJJJ-MM-TT", a(0)),
            "settings.holiday_name" => "Name eines Feiertags: höchstens 60 Zeichen".into(),
            "settings.overflow_range" => "Überlauf: zwischen 15 und 3600 Sekunden".into(),
            "settings.hold_music" => format!("Wartemusik «{}» unbekannt", a(0)),
            "settings.language" => format!("Sprache «{}» unbekannt", a(0)),
            "settings.languages" => format!(
                "Warteschlange «{}»: eine bis vier verschiedene Sprachen",
                a(0)
            ),
            "settings.queues_count" => "Eine bis zwanzig Warteschlangen".into(),
            "settings.queue_id" => format!(
                "Kennung «{}»: nur Kleinbuchstaben, Ziffern und -, höchstens 30 Zeichen",
                a(0)
            ),
            "settings.queue_dup" => format!("Kennung «{}» kommt doppelt vor", a(0)),
            "settings.number" => format!("Warteschlange «{}»: Nummer höchstens 30 Zeichen", a(0)),
            "settings.queue_groups" => format!(
                "Warteschlange «{}»: höchstens zehn Gruppen, jede als Objekt-ID (GUID)",
                a(0)
            ),
            "settings.supervisor_groups" => {
                "Aufsichtsgruppen: höchstens zehn, jede als Objekt-ID (GUID)".into()
            }
            "settings.quick" => format!("Warteschlange «{}»: höchstens acht Schnellziele", a(0)),
            "settings.quick_target" => format!("Schnellziel «{}» ungültig", a(0)),
            "settings.queue_target" => format!(
                "Warteschlange «{}»: Ziel «queue:{}» gibt es nicht oder zeigt auf sich selbst",
                a(0),
                a(1)
            ),
            "settings.entry" => format!(
                "Warteschlange «{}»: Ressourcenkonto als Objekt-ID (GUID) angeben",
                a(0)
            ),
            "settings.entry_dup" => format!(
                "Warteschlange «{}»: Ressourcenkonto ist schon einer anderen Warteschlange zugeordnet",
                a(0)
            ),
            "callback.gone" => "Eintrag nicht mehr vorhanden".into(),
            "settings.contact_groups_max" => "Höchstens zwanzig Kontaktgruppen".into(),
            "settings.contact_group" => format!(
                "Kontaktgruppe «{}»: Name 1 bis 40 Zeichen, Abteilung angeben bzw. Gruppe als Objekt-ID (GUID)",
                a(0)
            ),
            "settings.contact_group_dup" => {
                format!("Kontaktgruppe «{}» kommt doppelt vor", a(0))
            }
            "settings.overflow_target" => format!("Überlauf: «{}» ist kein gültiges Ziel", a(0)),
            "settings.closed_target" => format!(
                "Ausserhalb der Öffnungszeiten: «{}» ist kein gültiges Ziel",
                a(0)
            ),
            "settings.days" => "Öffnungszeiten: sieben Wochentage erwartet".into(),
            "settings.slots" => format!("Wochentag {}: höchstens vier Zeitfenster", a(0)),
            "settings.slot_order" => {
                format!("Wochentag {}: Ende muss nach dem Beginn liegen", a(0))
            }
            "settings.time" => format!("Uhrzeit «{}» ungültig (HH:MM)", a(0)),
            "settings.save" => format!("Einstellungen nicht gespeichert: {}", a(0)),
            "audio.empty" => "Die Datei ist leer".into(),
            "audio.too_big" => "Die Datei ist grösser als 25 MB".into(),
            "audio.too_short" => "Kürzer als eine halbe Sekunde oder nur Stille".into(),
            "audio.too_long" => format!("{} Sekunden lang, erlaubt sind höchstens {}", a(0), a(1)),
            "audio.unsupported" => "Format nicht erkannt (WAV, MP3, M4A, OGG oder FLAC)".into(),
            "audio.unreadable" => format!("Datei lässt sich nicht lesen: {}", a(0)),
            "audio.missing" => "Keine Datei vorhanden".into(),
            "audio.aborted" => "Umwandlung abgebrochen".into(),
            "audio.store" => format!("Datei nicht gespeichert: {}", a(0)),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.german())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deutsche_meldung_mit_platzhaltern() {
        let f = Fault::with("audio.too_long", &[&40, &30]);
        assert_eq!(f.german(), "40 Sekunden lang, erlaubt sind höchstens 30");
        assert_eq!(f.args, vec!["40", "30"]);
        assert_eq!(Fault::new("unbekannt").german(), "unbekannt");
    }
}
