//! Öffnungszeiten, z. B. «Mo-Fr 08:00-12:00,13:30-17:00; Sa 09:00-11:30».
//! Leer = immer offen.

use crate::fault::Fault;
use chrono::{Datelike, NaiveTime, Timelike, Weekday};

const DAYS: [(&str, Weekday); 7] = [
    ("mo", Weekday::Mon),
    ("di", Weekday::Tue),
    ("mi", Weekday::Wed),
    ("do", Weekday::Thu),
    ("fr", Weekday::Fri),
    ("sa", Weekday::Sat),
    ("so", Weekday::Sun),
];

#[derive(Clone, Debug, Default)]
pub struct Hours {
    /// pro Wochentag (Mo = 0) die offenen Zeitfenster in Minuten ab Mitternacht
    slots: [Vec<(u32, u32)>; 7],
    always: bool,
}

fn day(s: &str) -> Result<usize, String> {
    let s = s.trim().to_lowercase();
    DAYS.iter()
        .position(|(n, _)| *n == s)
        .ok_or_else(|| format!("Unbekannter Wochentag «{s}» (Mo, Di, Mi, Do, Fr, Sa, So)"))
}

fn minutes(s: &str) -> Result<u32, String> {
    let t = NaiveTime::parse_from_str(s.trim(), "%H:%M")
        .map_err(|_| format!("Ungültige Zeit «{}» (HH:MM)", s.trim()))?;
    Ok(t.hour() * 60 + t.minute())
}

impl Hours {
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut h = Hours::default();
        if spec.trim().is_empty() {
            h.always = true;
            return Ok(h);
        }
        for part in spec.split(';').filter(|p| !p.trim().is_empty()) {
            let (days, times) = part
                .trim()
                .split_once(' ')
                .ok_or_else(|| format!("«{}»: Tage und Zeiten fehlen", part.trim()))?;
            let mut list = Vec::new();
            for d in days.split(',') {
                match d.split_once('-') {
                    Some((a, b)) => {
                        let (a, b) = (day(a)?, day(b)?);
                        if a > b {
                            return Err(format!("«{d}»: Bereich rückwärts"));
                        }
                        list.extend(a..=b);
                    }
                    None => list.push(day(d)?),
                }
            }
            for t in times.split(',') {
                let (a, b) = t
                    .split_once('-')
                    .ok_or_else(|| format!("«{t}»: Zeitfenster als HH:MM-HH:MM angeben"))?;
                let (a, b) = (minutes(a)?, minutes(b)?);
                if a >= b {
                    return Err(format!("«{t}»: Ende muss nach dem Beginn liegen"));
                }
                for &d in &list {
                    h.slots[d].push((a, b));
                }
            }
        }
        Ok(h)
    }

    /// Aus der Wochenansicht der Einstellungen (Mo = 0), Zeiten als «HH:MM».
    pub fn from_week(always: bool, week: &[Vec<[String; 2]>]) -> Result<Self, Fault> {
        let mut h = Hours {
            always,
            ..Default::default()
        };
        if always {
            return Ok(h);
        }
        if week.len() != 7 {
            return Err(Fault::new("settings.days"));
        }
        for (d, slots) in week.iter().enumerate() {
            if slots.len() > 4 {
                return Err(Fault::with("settings.slots", &[&(d + 1)]));
            }
            for [a, b] in slots {
                let m = |t: &str| minutes(t).map_err(|_| Fault::with("settings.time", &[&t]));
                let (a, b) = (m(a)?, m(b)?);
                if a >= b {
                    return Err(Fault::with("settings.slot_order", &[&(d + 1)]));
                }
                h.slots[d].push((a, b));
            }
            h.slots[d].sort_unstable();
        }
        Ok(h)
    }

    /// Wochenansicht für die Einstellungen
    pub fn to_week(&self) -> (bool, Vec<Vec<[String; 2]>>) {
        let f = |m: u32| format!("{:02}:{:02}", m / 60, m % 60);
        (
            self.always,
            self.slots
                .iter()
                .map(|d| d.iter().map(|&(a, b)| [f(a), f(b)]).collect())
                .collect(),
        )
    }

    /// Ist zu dieser lokalen Zeit geöffnet?
    pub fn is_open<T: Datelike + Timelike>(&self, now: &T) -> bool {
        if self.always {
            return true;
        }
        let d = now.weekday().num_days_from_monday() as usize;
        let m = now.hour() * 60 + now.minute();
        self.slots[d].iter().any(|&(a, b)| m >= a && m < b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, 0)
            .unwrap()
    }

    #[test]
    fn parses_and_checks() {
        let h = Hours::parse("Mo-Fr 08:00-12:00,13:30-17:00; Sa 09:00-11:30").unwrap();
        // 18.12.2026 ist ein Freitag
        assert!(h.is_open(&at(2026, 12, 18, 8, 0)));
        assert!(!h.is_open(&at(2026, 12, 18, 12, 0)));
        assert!(h.is_open(&at(2026, 12, 18, 16, 59)));
        assert!(!h.is_open(&at(2026, 12, 18, 17, 0)));
        assert!(h.is_open(&at(2026, 12, 19, 10, 0)));
        assert!(!h.is_open(&at(2026, 12, 20, 10, 0)));
    }

    #[test]
    fn week_roundtrip() {
        let h = Hours::parse("Mo-Fr 08:00-12:00,13:30-17:00").unwrap();
        let (always, week) = h.to_week();
        assert!(!always);
        assert_eq!(
            week[0],
            vec![
                ["08:00".to_string(), "12:00".to_string()],
                ["13:30".to_string(), "17:00".to_string()]
            ]
        );
        assert!(week[6].is_empty());
        let h2 = Hours::from_week(false, &week).unwrap();
        assert!(h2.is_open(&at(2026, 12, 18, 9, 0)));
        assert!(!h2.is_open(&at(2026, 12, 20, 9, 0)));
        assert!(Hours::from_week(false, &week[..3]).is_err());
    }

    #[test]
    fn empty_is_always_open() {
        assert!(Hours::parse("").unwrap().is_open(&at(2026, 12, 20, 3, 0)));
    }

    #[test]
    fn rejects_garbage() {
        assert!(Hours::parse("Xy 08:00-12:00").is_err());
        assert!(Hours::parse("Mo 12:00-08:00").is_err());
        assert!(Hours::parse("Fr-Mo 08:00-12:00").is_err());
        assert!(Hours::parse("Mo 8-12").is_err());
    }
}
