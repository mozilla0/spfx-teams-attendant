# Changelog

Alle nennenswerten Änderungen an diesem Projekt. Format nach [Keep a Changelog](https://keepachangelog.com/de/1.1.0/), Versionen nach [SemVer](https://semver.org/lang/de/).

## [0.11.1] – 2026-12-28

### Behoben

- Die Wartezeit in der Konsole zählt ruhig im Sekundentakt. Bisher sprang sie bei jeder Abfrage des Bots vor und zurück, und die längste Wartezeit zählte in Zweierschritten.

## [0.11.0] – 2026-12-28

### Neu

- Ausserhalb der Öffnungszeiten: Nach der Ansage direkt in die Voicemail eines Teams-Benutzers weiterleiten, ohne dass es bei ihm klingelt; der Anruf erscheint zusätzlich in den Rückrufen. Nimmt Teams die Übergabe nicht an, übernimmt die Combox.

## [0.10.1] – 2026-12-28

### Behoben

- Kontakte und Weiterleitungsziele zeigen nur noch Konten mit aktiver Teams-Lizenz. Bisher erschienen auch Bookings-Kalender, freigegebene Postfächer und Admin-Konten ohne Lizenz.

## [0.10.0] – 2026-12-28

### Neu

- Überlauf in die Combox des Bots: Nach der Wartezeit kann der Anrufer eine Nachricht hinterlassen, sie erscheint in den Rückrufen.
- Überlauf direkt in die Voicemail eines Teams-Benutzers, ohne dass es bei ihm klingelt; der Anruf erscheint zusätzlich in den Rückrufen. Nimmt Teams die Übergabe nicht an, übernimmt die Combox. Nutzt die Beta-Schnittstelle von Microsoft Graph.

### Behoben

- Wer während der Öffnungszeiten in der Combox auflegt, ohne eine Nachricht zu hinterlassen, erscheint neu in den Rückrufen.
- Eine Nachricht konnte verloren gehen, wenn Microsoft die Aufnahme erst nach dem Auflegen meldete.

## [0.9.1] – 2026-12-28

### Behoben

- Einstellungen › Weiterleiten an: Ein neues Schnellziel zeigte in der Auswahl «entfernen» statt einer Aufforderung. Neu steht dort «Ziel wählen …», zum Entfernen gibt es einen eigenen Knopf pro Zeile.
- Nach dem Entfernen eines Schnellziels konnte die nächste Zeile fälschlich als Telefonnummer erscheinen.

## [0.9.0] – 2026-12-21

### Neu

- Zugriff pro Warteschlange: Entra-Gruppen bestimmen, wer eine Warteschlange sieht und bedient (Anrufe, Rückrufe, Tageszahlen); Aufsichtsgruppen und die Rolle Vermittlung.Admin sehen alle. Der Bot prüft die Mitgliedschaft serverseitig.
- Anruf in eine andere Warteschlange schieben (`queue:<kennung>`), auch als Überlauf oder Ziel ausserhalb der Öffnungszeiten; die angezeigte Wartezeit läuft weiter, höchstens drei Verschiebungen.
- Schnellziele pro Warteschlange beim ausgewählten Anruf.
- Knopf «In die Combox» für einen wartenden Anruf.
- Tageszahlen pro Warteschlange.
- Statusleiste der gewählten Warteschlange: geöffnet bis bzw. geschlossen ab, Nummer, Überlauf, freie Personen im Team.
- Rückrufe als eigener Tab mit Anzahl.
- Sprache der Konsole von Hand wählbar (Auto, DE, FR, IT, EN).
- Hinweis «bekannte Nummer» mit der Zahl früherer Anrufe der letzten 30 Tage (nur als Hash gespeichert, `history.json`).
- Design: helles oder dunkles Schema, Akzent- und Kopffarbe, eckige Ecken, Titel, Logo und Schriften (nur von derselben SharePoint-Umgebung) in den Web-Part-Eigenschaften bzw. über die Tenant-Eigenschaft `VermittlungDesign`.

### Geändert

- `setup.ps1` setzt zusätzlich die Graph-Berechtigungen `GroupMember.Read.All` und `User.ReadBasic.All` (Prüfung der Gruppenmitgliedschaft).
- Bei mehr als drei Warteschlangen zeigt der Kopf keine Statusabzeichen mehr; dafür gibt es die Statusleiste.

### Sicherheit

- Aktionen auf Anrufe und Rückrufe fremder Warteschlangen werden mit 403 abgelehnt; lässt sich die Mitgliedschaft nicht prüfen, bleiben nur Warteschlangen ohne Gruppen sichtbar.

## [0.8.3] – 2026-12-21

### Behoben

- In Teams erschienen Symbol und Name «Vermittlung» doppelt (Kopf von Teams und Kopf der Konsole). In Teams zeigt die Konsole nur noch die Tabs; im SharePoint-Web-Part bleibt der Kopf wie bisher.

## [0.8.2] – 2026-12-21

### Neu

- Eigenes Symbol im SharePoint-App-Katalog (bisher Standardsymbol).

## [0.8.1] – 2026-12-21

### Behoben

- Tab «Einstellungen» blieb leer, wenn der Bot auf dem Server älter als 0.6 war (Einstellungen ohne Warteschlangen). Die Konsole meldet das jetzt und verlangt ein Update des Bots.
- Fehler beim Anzeigen führen nicht mehr zu einer leeren Fläche, sondern zu einer Meldung mit «Nochmals versuchen».

### Neu

- Hinweis oben in der Konsole, wenn der Bot eine ältere Version als die Konsole hat.

## [0.8.0] – 2026-12-21

### Neu

- Hinweiston bei neuen Anrufen in der Konsole, mit Erinnerung alle 30 Sekunden, solange ein Anruf wartet. Schalter «Ton an/aus» im Kopf, gespeichert pro Benutzer im Browser. Der Ton wird im Browser erzeugt (keine Datei, keine externe Quelle); Browser geben Ton erst nach einem Klick in die Konsole frei.

### Behoben

- Tageszahlen zeigen 0 statt einer leeren Stelle, wenn der Bot eine Zahl (z. B. «Nachrichten» bei einem älteren Bot) nicht liefert.

## [0.7.0] – 2026-12-19

### Neu

- Kontaktgruppen: Im Tab Einstellungen legt ein Admin fest, welche Chips über der Kontaktliste stehen – Abteilungen (Feld «Abteilung» in Entra ID) oder Entra-Gruppen bzw. Teams, mit eigener Beschriftung und Reihenfolge. Gruppen zählen auch Mitglieder verschachtelter Gruppen. Alle Vermittler sehen dieselben Chips; ohne Eintrag bleiben es die fünf grössten Abteilungen.

### Geändert

- Der Web Part verlangt zusätzlich die delegierte Graph-Berechtigung `GroupMember.Read.All` (Gruppen suchen und Mitglieder lesen). Nach dem Hochladen im SharePoint Admin Center unter «API-Zugriff» genehmigen.

## [0.6.1] – 2026-12-19

### Geändert

- In Teams entfällt das Kürzel des angemeldeten Benutzers oben rechts, Teams zeigt das Konto bereits an. Im SharePoint-Web-Part lässt es sich in den Eigenschaften unter «Anzeige» ausschalten.

## [0.6.0] – 2026-12-19

### Neu

- Mehrere Warteschlangen: pro Ressourcenkonto (Nummer) eine eigene Warteschlange mit Sprachen, Öffnungszeiten, Feiertagen, Überlauf und Verhalten ausserhalb der Öffnungszeiten. Die Konsole zeigt alle zusammen oder gefiltert, die Einstellungen bieten schon angerufene Ressourcenkonten zur Auswahl an.
- Sprachmenü: Hat eine Warteschlange mehrere Sprachen, wählt der Anrufer mit einer Taste; ohne Taste gilt nach 20 Sekunden die erste Sprache. Ansagen des Menüs in Deutsch, Französisch, Italienisch und Englisch.
- Combox: Ausserhalb der Öffnungszeiten kann der Anrufer eine Nachricht hinterlassen (bis 2 Minuten). Eingebaute Ansage in vier Sprachen, eigene Ansage hochladbar.
- Rückrufliste in der Konsole: aufgelegte Anrufer und Nachrichten, anhören, in Teams zurückrufen, als erledigt markieren. Einträge erledigen sich selbst, wenn der Anrufer später verbunden wird; Löschung nach 30 Tagen.
- Eigene Ansagen je Sprache.

### Geändert

- Einstellungen im neuen Format mit Warteschlangen; eine bestehende `settings.json` wird beim Start übernommen.
- `setup.ps1` setzt zusätzlich die Graph-Berechtigung `Calls.AccessMedia.All` (für die Combox).

### Sicherheit

- Nachrichten der Combox liegen nur auf dem eigenen Server und sind nur mit der Rolle `Vermittlung.Operator` oder `Vermittlung.Admin` abrufbar; jedes Anhören wird mit Benutzer protokolliert.

## [0.5.0] – 2026-12-18

### Neu

- Konsole und Einstellungen in Deutsch, Englisch, Französisch und Italienisch. Die Sprache kommt aus Teams bzw. SharePoint; Teams-App und Web Part tragen Name und Beschreibung in allen vier Sprachen.
- Sprache der Ansagen in den Einstellungen wählbar (Deutsch, Französisch, Italienisch, Englisch): eingebaute Begrüssung und Ansage ausserhalb der Öffnungszeiten in allen vier Sprachen. Die Sprache gilt auch für Weiterleitungen an Nummern. Eigene Ansagen gelten in jeder Sprache.

### Geändert

- Der Bot meldet Fehler und Hinweise mit einem Code; die Konsole zeigt sie in der Sprache des Benutzers. Die deutsche Meldung bleibt im Log.
- Beim Überlauf zeigt die Konsole «Wird verbunden: <Ziel>» statt «Überlauf».

## [0.4.2] – 2026-12-18

### Behoben

- Einstellungen: Eingabefelder streckten die Karten in die Höhe, dadurch entstanden grosse leere Flächen. Felder wachsen jetzt nur noch nebeneinander in einer Zeile.

### Geändert

- README mit Screenshots von Konsole und Einstellungen (Beispieldaten); Hinweis, dass neue Rollen erst mit einem neuen Token gelten.

## [0.4.1] – 2026-12-18

### Behoben

- Kommt eine Weiterleitung oder «Annehmen» nicht zustande, bleibt der Anruf nicht mehr auf «Wird verbunden» stehen: Nach 60 Sekunden ohne Ergebnis geht er zurück in die Warteschlange, die Wartemusik läuft weiter.
- Die Warteschlange zeigt dann einen verständlichen Hinweis («… nicht erreicht – Anruf wartet wieder») statt der technischen Meldung von Microsoft; Code und Subcode stehen weiterhin im Log.

## [0.4.0] – 2026-12-18

### Neu

- Reiter «Einstellungen» in der Konsole, nur für die neue App-Rolle `Vermittlung.Admin`: Name der Warteschlange, Öffnungszeiten pro Wochentag mit bis zu vier Zeitfenstern, Feiertage und Betriebsferien, Überlauf (Sekunden und Ziel), Ziel ausserhalb der Öffnungszeiten, Wartemusik.
- Ziele als Kontakt aus dem Verzeichnis oder als Telefonnummer wählbar.
- Eigene Ansagen (Begrüssung, ausserhalb der Öffnungszeiten) und eigene Wartemusik hochladen, anhören und zurücksetzen; der Bot wandelt WAV, MP3, M4A, OGG und FLAC um.
- Änderungen gelten sofort, ohne Neustart; gespeichert in `deploy/data/`.
- `setup.ps1 -AdminGroupId` weist die Rolle `Vermittlung.Admin` einer Gruppe zu.

### Geändert

- Docker Compose bindet `deploy/data/` beschreibbar ein; `ops.sh update` legt das Verzeichnis mit den passenden Rechten an.

### Sicherheit

- Einstellungen und Ansagen nur mit Rolle `Vermittlung.Admin`; jede Änderung wird mit Benutzer protokolliert.

## [0.3.3] – 2026-12-18

### Behoben

- Bot: Scheitert eine Weiterleitung, steht der Grund von Microsoft (Code, Subcode, Meldung) im Log. Mit `RUST_LOG=attendant_bot=debug` schreibt der Bot jede Meldung der Calling-Plattform gekürzt mit.

## [0.3.2] – 2026-12-18

### Behoben

- Konsole: Ohne Favoriten zeigt die Kontaktliste beim Start «Alle» statt einer leeren Liste.
- Konsole: Liefert Teams als Anrufernamen nur die Nummer, erscheint der Name aus dem Verzeichnis oder «Unbekannt».
- Konsole: «Weiterleiten an Kontakt» ohne gewählte Person springt zur Kontaktsuche, statt gesperrt zu sein.

## [0.3.1] – 2026-12-18

### Behoben

- Konsole in Teams: «Anmeldung ohne MFA ist nicht erlaubt», obwohl die Anmeldung mit MFA erfolgte. Das Token, das SharePoint für die Konsole holt, enthält keinen `amr`-Claim.

### Sicherheit

- Tokens ohne `amr` werden mit Tenant, Scope `access` und Rolle `Vermittlung.Operator` akzeptiert; die MFA kommt von der Anmeldung am Tenant. Tokens mit `amr` ohne MFA-Methode lehnt der Bot weiterhin ab.

## [0.3.0] – 2026-12-18

### Neu

- Konsole: Link «Version x.y.z» unten rechts öffnet alle Versionen mit Datum und Änderungen sowie die Version von Konsole und Bot. Das Changelog wird beim Build aus `CHANGELOG.md` eingebettet.

## [0.2.3] – 2026-12-18

### Behoben

- Fehlt der MFA-Nachweis im Token der Konsole, nennt die Meldung jetzt die Anmeldemethoden im Token und den Weg zur Lösung (Conditional Access für die App «Vermittlung»).
- README: Conditional Access als eigener Einrichtungsschritt; Hinweise für «Access is denied» beim Setzen der Tenant-Eigenschaften.

## [0.2.2] – 2026-12-18

### Behoben

- `setup.ps1`: Scheitert die Zuweisung der Nummer (z. B. weil die Lizenz noch nicht verteilt ist), meldet das Skript nicht mehr fälschlich «zugewiesen».
- `setup.ps1`: Die Tenant-Eigenschaften für die Teams-App laufen in einem eigenen Lauf (`-SkipEntra -SkipTeams`); PnP.PowerShell stürzte ab, wenn die Graph- und Teams-Module in derselben Sitzung geladen waren.

## [0.2.1] – 2026-12-18

### Behoben

- `setup.ps1`: Nach dem Anlegen des Ressourcenkontos wartet das Skript, bis das Konto in Entra ID sichtbar ist (bis 5 Minuten), statt mit «Resource does not exist» abzubrechen. Die Abfrage läuft über die Objekt-ID.

## [0.2.0] – 2026-12-18

### Neu

- Bicep-Template und ARM-Vorlage (`deploy/azure/`) für den Azure Bot mit Teams-Kanal und aktivierten Anrufen, Namen nach den Konventionen des Cloud Adoption Framework.
- App-Logo für die Entra-App-Registrierung (`assets/entra-app-logo.png`).

## [0.1.0] – 2026-12-18

### Neu

- Telefonie-Bot (`bot/`): nimmt Anrufe auf dem Ressourcenkonto an, spielt Begrüssung und Wartemusik und führt eine Warteschlange.
- Übernehmen: Der Vermittler holt einen wartenden Anruf mit einem Klick in sein Teams.
- Direkt weiterleiten aus der Warteschlange an einen Teams-Benutzer oder eine Telefonnummer, Auflegen.
- Überlauf nach einstellbarer Wartezeit an einen Benutzer oder eine Nummer.
- Öffnungszeiten mit Ansage ausserhalb der Zeiten, danach Weiterleitung oder Auflegen.
- Tageszahlen: übernommen, weitergeleitet, Überlauf, aufgelegt in der Warteschlange, ausserhalb der Öffnungszeiten.
- Konsole als Teams-App (SPFx-Web-Part «Vermittlung»): Warteschlange, Kontakte mit Präsenz, Kalender des gewählten Kontakts, Favoriten.
- Einrichtungsskript für Ressourcenkonto, Nummer, App-Rolle und Berechtigungen.

### Sicherheit

- Bot meldet sich bei Graph nur mit Zertifikat an (private_key_jwt), ein Client-Secret wird beim Start abgewiesen.
- Benachrichtigungen der Calling-Plattform werden über deren signiertes Token geprüft.
- Schnittstelle der Konsole nur mit Zugriffstoken für den Scope `access`, MFA-Pflicht und App-Rolle `Vermittlung.Operator`.
