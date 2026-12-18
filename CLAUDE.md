# Regeln für dieses Repo

- **Sprache:** Doku und Code-Kommentare auf Deutsch, Schweizer Rechtschreibung (ss statt ß). Die Oberfläche gibt es in Deutsch, Englisch, Französisch und Italienisch: Neue Texte immer in `spfx/src/webparts/vermittlung/i18n.ts` in allen vier Sprachen (der Build schlägt fehl, wenn eine fehlt), neue Fehler des Bots mit Code in `bot/src/fault.rs` und Übersetzung `err.<code>` in der Konsole. Eingebaute Ansagen in allen vier Sprachen.
- **Keine Firmen- oder Providernamen** in Code, Konfiguration und Doku.
- **Changelog-Pflicht:** Jede Änderung, die Nutzer oder Betrieb betrifft, kommt im selben Commit in `CHANGELOG.md` (Keep a Changelog, Abschnitte nur Neu / Geändert / Behoben / Sicherheit, Kopf `## [x.y.z] – JJJJ-MM-TT`).
- **Version:** oberste Version im Changelog = `bot/Cargo.toml` (und `Cargo.lock`) = `spfx/package.json` = `spfx/config/package-solution.json` (vierstellig) = `teams/manifest.json`. SemVer: neue Funktion → Minor, Fehlerbehebung → Patch. Nach einer Versionsänderung `teams/TeamsSPFxApp.zip` neu packen.
- **Checks vor jedem Commit:**
  - `cd bot && cargo fmt --check && cargo clippy --release --all-targets -- -D warnings && cargo test --release`
  - `cd spfx && npm run build` ohne Fehler und Warnungen
  - `shellcheck -S warning deploy/*.sh`
- **Commits:** direkt auf `main`. Commit-Titel und -Beschreibung im Antworttext nennen, keine separate Commit-Datei.
- **Anmeldung:** Der Bot meldet sich bei Graph nur mit Zertifikat an (private_key_jwt). **Kein Client-Secret**, auch nicht als Fallback. Benachrichtigungen der Calling-Plattform immer über deren Token prüfen. Die Schnittstelle der Konsole verlangt Scope `access` und die Rolle `Vermittlung.Operator`; Einstellungen ändern (`/api/admin/…`) nur mit `Vermittlung.Admin`. Enthält das Token `amr`, muss darin MFA stehen; Tokens ohne `amr` (so liefert SharePoint sie für die Konsole) sind bewusst zugelassen, die MFA kommt dann von der Anmeldung am Tenant. Diese Ausnahme nicht weiter lockern.
- **Konsole (SPFx):** Daten nur im Namen des angemeldeten Benutzers (`AadHttpClient`, `MSGraphClientV3`, `SPHttpClient`); keine Geheimnisse im Client, keine externen Quellen.
- **Geheimnisse:** nur in `deploy/.env` und `deploy/secrets/` auf dem Server, nie im Repo oder im Chat.
