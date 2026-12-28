# Vermittlung für Microsoft Teams

**Deutsch** · [English](README.en.md)

Vermittlungskonsole als Teams-App mit eigenem Telefonie-Bot. Anrufe auf eine Nummer (z. B. die Zentrale) landen in einer Warteschlange. Der Vermittler sieht sie in Teams, übernimmt sie oder leitet sie direkt weiter. Daneben stehen Kontakte mit Präsenz und Kalender.

Alles läuft in Microsoft Teams. Die Nummer kann über Direct Routing (eigener SBC) oder einen Calling Plan kommen.

Konsole und Einstellungen gibt es in Deutsch, Englisch, Französisch und Italienisch (Sprache aus Teams). Die eingebauten Ansagen gibt es in denselben vier Sprachen; welche gilt, wird in den Einstellungen gewählt.

![Konsole: Warteschlange, ausgewählter Anruf, Kontakte mit Präsenz und Kalender](docs/screenshots/konsole.png)

*Konsole mit Beispieldaten: Warteschlange links, ausgewählter Anruf in der Mitte, Kontakte mit Teams-Präsenz und Kalender rechts.*

```
Anrufer ──► Nummer am Ressourcenkonto ──► Bot (dieses Repo, bot/)
                                            │  Warteschlange, Begrüssung, Wartemusik,
                                            │  Überlauf, Öffnungszeiten
                                            ▼
                     Konsole (SPFx-Web-Part in Teams) ──► «Annehmen» / «Weiterleiten»
                                                         │
                                Teams des Vermittlers ◄──┘  oder Kollege / Nummer
```

| Teil | Ordner | Technik |
|---|---|---|
| Telefonie-Bot | `bot/` | Rust (axum), Microsoft Graph Calling API mit service-hosted media |
| Konsole | `spfx/` | SPFx 1.24 (React), als persönliche Teams-App und als Web Part |
| Teams-App-Paket | `teams/` | Manifest 1.25 für die Konsole |
| Betrieb | `deploy/` | Docker Compose, `install.sh`, `ops.sh` |
| Einrichtung | `scripts/setup.ps1` | Entra ID, Ressourcenkonto, Nummer, Tenant-Eigenschaften |

## Funktionen

- **Warteschlange:** Begrüssung, danach Wartemusik in Schleife. Die Konsole zeigt Nummer, Name (aus dem Verzeichnis, falls bekannt), Inland/Ausland und Wartezeit.
- **Annehmen:** Der Anruf klingelt im Teams des Vermittlers. Halten, Rückfrage und Weiterleiten erledigt er danach direkt im Teams-Gespräch.
- **Direkt weiterleiten** aus der Warteschlange an einen Kontakt (Teams) oder eine Telefonnummer, **Beenden**.
- **Überlauf** nach einstellbarer Wartezeit an einen Benutzer, eine Nummer, die Combox des Bots oder direkt in die Voicemail eines Teams-Benutzers (Graph-Beta; scheitert die Übergabe, übernimmt die Combox).
- **Öffnungszeiten:** ausserhalb Ansage, danach Weiterleitung (Benutzer, Nummer oder direkt in die Voicemail eines Teams-Benutzers), Combox oder Auflegen.
- **Kontakte:** alle Konten mit aktiver Teams-Lizenz (ohne Gäste, Bookings-Kalender und freigegebene Postfächer), Suche, Favoriten, Präsenz aus Teams, belegte Zeiten von heute. Filter-Chips nach Abteilung oder Entra-Gruppe bzw. Team, festgelegt unter Einstellungen › Kontaktgruppen (ohne Eintrag: die fünf grössten Abteilungen).
- **Mehrere Warteschlangen:** pro Ressourcenkonto (Nummer) eine eigene Warteschlange mit Sprachen, Öffnungszeiten, Feiertagen, Überlauf und Verhalten ausserhalb der Öffnungszeiten, z. B. eine pro Filiale. Die Konsole zeigt alle zusammen oder gefiltert.
- **Sprachmenü:** Hat eine Warteschlange mehrere Sprachen, wählt der Anrufer mit einer Taste («Für Deutsch drücken Sie die Eins …»). Ohne Taste gilt nach 20 Sekunden die erste Sprache.
- **Combox:** Ausserhalb der Öffnungszeiten oder als Überlauf kann der Anrufer eine Nachricht hinterlassen (bis 2 Minuten, Ende mit # oder Stille).
- **Rückrufliste** (eigener Tab): Anrufer, die in der Warteschlange aufgelegt haben, und Nachrichten der Combox. Anhören, mit einem Klick in Teams zurückrufen, als erledigt markieren. Wird der Anrufer später verbunden, erledigt sich der Eintrag selbst. Einträge und Nachrichten werden nach 30 Tagen gelöscht.
- **Zugriff pro Warteschlange:** Jede Warteschlange kann Entra-Gruppen haben; nur deren Mitglieder sehen ihre Anrufe, Rückrufe und Tageszahlen und dürfen sie bedienen. Aufsichtsgruppen (z. B. die Geschäftsleitung) und die Rolle `Vermittlung.Admin` sehen alle. Der Bot prüft die Mitgliedschaft (auch verschachtelt) und lehnt Aktionen auf fremde Warteschlangen ab.
- **Statusleiste:** Ist eine Warteschlange gewählt (oder nur eine sichtbar): geöffnet bis bzw. geschlossen ab, Nummer, Überlauf und wie viele im Team frei sind.
- **Weiterleiten:** Schnellziele pro Warteschlange (Person, Nummer oder andere Warteschlange), Anruf in eine andere Warteschlange schieben (die angezeigte Wartezeit läuft weiter), Anrufer in die Combox schicken. Überlauf und Ziel ausserhalb der Öffnungszeiten können auch eine andere Warteschlange sein.
- **Bekannte Nummern:** Die Konsole zeigt, wie oft eine Nummer in den letzten 30 Tagen angerufen hat (gespeichert nur als Hash).
- **Design:** dunkles oder helles Schema, Akzent- und Kopffarbe, eckige Ecken, eigene Schriften und Logo (Dateien auf derselben SharePoint-Umgebung) in den Web-Part-Eigenschaften; für die Teams-App über die Tenant-Eigenschaft `VermittlungDesign`. Sprache von Hand wählbar (Auto, DE, FR, IT, EN).
- **Hinweiston:** bei neuen Anrufen und alle 30 Sekunden, solange jemand wartet; im Kopf der Konsole ein- und ausschaltbar.
- **Tageszahlen:** übernommen, weitergeleitet, Überlauf, aufgelegt, geschlossen, Nachrichten.
- **Einstellungen in der Konsole** (nur Rolle `Vermittlung.Admin`): Name der Warteschlange, Öffnungszeiten pro Wochentag, Feiertage, Überlauf und Ziel ausserhalb der Öffnungszeiten (Kontakt oder Nummer), Wartemusik, eigene Ansagen hochladen und anhören (WAV, MP3, M4A, OGG, FLAC – der Bot wandelt sie um).

### Grenzen der Plattform

Der Bot steuert das Gespräch nur, solange es zwischen Anrufer und Bot läuft. Microsoft erlaubt Weiterleitungen aus einem Gruppengespräch nur zwischen Teams-Benutzern desselben Tenants, an Telefonnummern nur aus einem Gespräch mit dem Ressourcenkonto. Deshalb übergibt der Bot beim «Annehmen» das ganze Gespräch an den Vermittler. Halten und Rückfrage aus der Konsole heraus sind für eine spätere Version vorgesehen und müssen zuerst im Echtbetrieb getestet werden.

Weitere Grenzen:
- Die Warteschlange liegt im Speicher des Bots: Ein Neustart beendet wartende Anrufe nicht, verliert aber ihre Anzeige in der Konsole.
- Präsenz kommt mit einigen Sekunden Verzögerung.
- Kommt eine Weiterleitung nicht zustande, meldet Microsoft das teils erst nach rund 30 Sekunden. Spätestens nach 60 Sekunden ohne Ergebnis geht der Anruf zurück in die Warteschlange, die Konsole zeigt einen Hinweis.
- Über Direct Routing schickt Teams beim Weiterleiten an einen Teams-Benutzer ein REFER ohne Benutzerteil an den SBC. Der SBC muss das auflösen können ([freeswitch-teams](https://github.com/mozilla0/freeswitch-teams) ab 0.14.1).

## Einrichtung

### 1. App-Registrierung in Entra ID

1. Neue App-Registrierung, Name **«Vermittlung»** (der Name muss so lauten, die Konsole fordert ihre Berechtigung unter diesem Namen an), Konten nur in diesem Organisationsverzeichnis.
2. **Kein Client-Secret anlegen.** Der Bot meldet sich nur mit Zertifikat an (Schritt 2).
3. API-Scope `access`, die App-Rollen `Vermittlung.Operator` und `Vermittlung.Admin` und die Graph-Berechtigungen `Calls.Initiate.All`, `Calls.JoinGroupCall.All`, `Calls.AccessMedia.All` (Combox) sowie `GroupMember.Read.All` und `User.ReadBasic.All` (Zugriff pro Warteschlange) setzt `scripts/setup.ps1` (Schritt 4).
4. MFA: Das Token, das SharePoint für die Konsole holt, enthält keinen `amr`-Claim. Der Bot akzeptiert es mit Tenant, Scope und Rolle; die MFA kommt von der Anmeldung am Tenant (Security Defaults oder Conditional Access). Enthält ein Token `amr` ohne MFA-Methode, lehnt der Bot es ab.
5. App-Logo: unter «Branding & Eigenschaften» `assets/entra-app-logo.png` hochladen (215 × 215 px).

### 2. Bot auf dem Server

Voraussetzung: Docker, ein Reverse Proxy mit TLS und eine öffentliche Adresse, z. B. `https://vermittlung.example.ch`. Microsoft ruft darüber `/calling` (Benachrichtigungen) und `/prompts/…` (Ansagen) auf. Der Bot prüft jede Benachrichtigung über das signierte Token der Calling-Plattform. Vor diese Adresse gehört deshalb keine zusätzliche Anmeldeseite.

```bash
git clone https://github.com/mozilla0/spfx-teams-attendant.git
cd spfx-teams-attendant/deploy
./install.sh
```

`install.sh` fragt Tenant-ID, Anwendungs-ID, Adresse und SharePoint-Adresse ab und legt `.env` an. Ausserdem erzeugt es das Zertifikat `secrets/entra.pem` (RSA 3072, 2 Jahre gültig) und zeigt den öffentlichen Teil `secrets/cert.pem` mit SHA-1-Fingerabdruck an. Diesen Teil in der App-Registrierung unter «Zertifikate & Geheimnisse» hochladen. Der private Schlüssel verlässt den Server nie.

Der Reverse Proxy leitet `https://vermittlung.example.ch` an `http://127.0.0.1:8085` weiter (Port über `BOT_PORT`).

### 3. Azure Bot (Calling)

Der Bot braucht eine Registrierung im Azure Bot Service mit aktiviertem Teams-Kanal für Anrufe. Die kostenlose Stufe F0 genügt.

Am einfachsten mit dem Template in `deploy/azure/` (Bicep oder ARM, gleicher Inhalt). Die Namen folgen dem Cloud Adoption Framework (`<Typ>-<Workload>-<Umgebung>-<Region>-<Instanz>`), z. B. `rg-vermittlung-prod-chn-001` und `bot-vermittlung-prod-chn-001`:

```bash
az group create -n rg-vermittlung-prod-chn-001 -l switzerlandnorth --tags workload=vermittlung environment=prod
az deployment group create -g rg-vermittlung-prod-chn-001 -f deploy/azure/bot.bicep \
  -p appId=<anwendungs-id> botUrl=https://vermittlung.example.ch
```

Ohne Bicep: `-f deploy/azure/azuredeploy.json` mit denselben Parametern, oder im Portal unter «Benutzerdefinierte Bereitstellung» die Datei laden.

Von Hand:

```bash
az bot create -g <ressourcengruppe> -n vermittlung-bot --app-type SingleTenant \
  --appid <anwendungs-id> --tenant-id <tenant-id> --sku F0
az bot msteams create -g <ressourcengruppe> -n vermittlung-bot \
  --enable-calling true --calling-web-hook https://vermittlung.example.ch/calling
```

Im Portal: Azure Bot → Kanäle → Microsoft Teams → Anrufe → «Anrufe aktivieren», Webhook `https://vermittlung.example.ch/calling`.

### 4. Ressourcenkonto, Nummer, Rollen

PowerShell 7 mit den Modulen `Microsoft.Graph.Authentication`, `MicrosoftTeams` und für den letzten Schritt `PnP.PowerShell`:

```powershell
./scripts/setup.ps1 -ClientId <anwendungs-id> `
  -ResourceAccountUpn vermittlung@contoso.ch `
  -PhoneNumber +41441234567 -VoiceRoutingPolicy "<richtlinie>" `
  -OperatorGroupId <gruppen-id> -AdminGroupId <gruppen-id>

# neue PowerShell-Sitzung:
./scripts/setup.ps1 -ClientId <anwendungs-id> -ResourceAccountUpn vermittlung@contoso.ch -SkipEntra -SkipTeams `
  -AppCatalogUrl https://contoso.sharepoint.com/sites/appcatalog `
  -BotUrl https://vermittlung.example.ch -PnPClientId <pnp-app-id>
```

Das Skript:
- ergänzt die App-Registrierung (Scope, Rolle, Graph-Berechtigungen mit Zustimmung);
- weist die Rollen den Gruppen der Vermittler und der Admins zu;
- verknüpft das Ressourcenkonto mit der App;
- weist die kostenlose Lizenz «Microsoft Teams Phone Resource Account» zu;
- setzt Direct-Routing-Nummer und Voice-Routing-Richtlinie;
- setzt die Tenant-Eigenschaften `VermittlungBotUrl` und `VermittlungApiResource` für die Teams-App.

Meldet `Set-PnPStorageEntity` «Access is denied», fehlen auf dem App-Katalog die Rechte: Konto als Websitesammlungsadministrator eintragen und benutzerdefinierte Skripts erlauben (im Admin Center verbunden):

```powershell
Set-PnPTenantSite -Identity https://contoso.sharepoint.com/sites/appcatalog -Owners "admin@contoso.onmicrosoft.com"
Set-PnPTenantSite -Identity https://contoso.sharepoint.com/sites/appcatalog -DenyAddAndCustomizePages:$false
```

Es kann mehrfach laufen. Kann Teams die Nummer noch nicht zuweisen, weil die Lizenz noch nicht verteilt ist, nach etwa 15 Minuten erneut starten.

Die Tenant-Eigenschaften (`-AppCatalogUrl`, `-BotUrl`, `-PnPClientId`) setzt das Skript in einem eigenen Lauf mit `-SkipEntra -SkipTeams` in einer **neuen PowerShell-Sitzung**: PnP.PowerShell stürzt ab, wenn die Graph- oder Teams-Module in derselben Sitzung geladen sind.

### 5. Konsole

1. `spfx-teams-attendant.sppkg` (aus den GitHub Actions oder `cd spfx && npm run build`) im App-Katalog hochladen und tenantweit bereitstellen.
2. SharePoint Admin Center → Erweitert → API-Zugriff: die Anforderungen für Microsoft Graph (`User.Read.All`, `Presence.Read.All`, `Calendars.ReadBasic`, `GroupMember.Read.All`) und «Vermittlung / access» genehmigen.
3. `teams/TeamsSPFxApp.zip` im Teams Admin Center hochladen und den Vermittlern per Setup-Richtlinie anheften.

Als Web Part auf einer SharePoint-Seite können Bot-Adresse und API auch in den Web-Part-Einstellungen stehen. Diese Einträge haben Vorrang vor den Tenant-Eigenschaften.

## Einstellungen und Rollen

| Rolle | Darf |
|---|---|
| `Vermittlung.Operator` | Konsole bedienen: annehmen, weiterleiten, beenden |
| `Vermittlung.Admin` | zusätzlich den Reiter «Einstellungen» |

![Einstellungen: Warteschlange, Öffnungszeiten, Feiertage, Ansagen und Wartemusik](docs/screenshots/einstellungen.png)

*Reiter «Einstellungen» mit Beispieldaten, nur für `Vermittlung.Admin`.*

Die Rollen werden in Entra ID unter Unternehmensanwendungen → «Vermittlung» → Benutzer und Gruppen zugewiesen, oder mit `setup.ps1 -OperatorGroupId … -AdminGroupId …`. Rollen gelten erst mit einem neuen Token. SharePoint hält das Token der Konsole bis zu einer Stunde, auch nach Ab- und Anmelden in Teams; zum Prüfen hilft ein privates Browserfenster.

Die Werte in `deploy/.env` sind die Vorgabe (eine Warteschlange für alle Anrufe). Sobald in der Konsole gespeichert wird, gelten die Einstellungen aus `deploy/data/settings.json`; hochgeladene Ansagen liegen in `deploy/data/prompts/`, die Rückrufliste in `deploy/data/callbacks.json`, Nachrichten der Combox in `deploy/data/voicemail/`. Alles gehört in die Datensicherung; die Nachrichten sind Personendaten.

### Mehrere Warteschlangen

1. Für jede Nummer ein Ressourcenkonto anlegen und mit der App verknüpfen (`setup.ps1 -ResourceAccountUpn … -PhoneNumber …`, je Konto ein Lauf).
2. Die Nummer einmal anrufen: Der Bot merkt sich das Konto, es erscheint unter Einstellungen › Ressourcenkonto in der Liste. Alternativ die Objekt-ID eintragen (`(Get-CsOnlineApplicationInstance -Identity konto@contoso.com).ObjectId`).
3. In den Einstellungen «+ Warteschlange», Konto wählen, Sprachen und Zeiten setzen, speichern.

Anrufe an ein Konto ohne eigene Warteschlange landen in der Warteschlange mit «Alle übrigen Anrufe».

### Zugriff pro Warteschlange (z. B. Standorte)

- Unter Einstellungen › Warteschlange › Zugriff die Gruppen wählen, die sie bedienen. Ohne Gruppe sehen alle Vermittler die Warteschlange.
- Unter Einstellungen › Aufsicht die Gruppen, die alle Warteschlangen sehen.
- Mitgliedschaften werden fünf Minuten zwischengespeichert; nach dem Speichern der Einstellungen sofort neu geprüft.
- Ziele in andere Warteschlangen heissen `queue:<kennung>` (Schnellziele, Überlauf, ausserhalb der Öffnungszeiten). Ein Anruf wird höchstens dreimal verschoben.

### Design für die Teams-App

In Teams gibt es keine Web-Part-Eigenschaften. Dort gilt die Tenant-Eigenschaft `VermittlungDesign` (JSON), z. B.:

```powershell
Set-PnPStorageEntity -Key VermittlungDesign -Value '{"scheme":"light","accent":"#0a6fb7","header":"#1a1a1a","square":true,"title":"Telefonzentrale","logoUrl":"/sites/assets/SiteAssets/logo.svg","fontUrl":"/sites/assets/SiteAssets/text.woff2"}'
```

Felder: `scheme` (`dark`/`light`), `accent`, `header` (#RRGGBB), `square`, `title`, `logoUrl`, `font`, `fontUrl`, `headFont`, `headFontUrl`. Logo und Schriften nur von derselben SharePoint-Umgebung; zu helle oder zu dunkle Akzentfarben werden für die Lesbarkeit angepasst.

## Konfiguration (`deploy/.env`)

| Variable | Bedeutung |
|---|---|
| `ENTRA_TENANT_ID`, `ENTRA_CLIENT_ID` | Tenant und App-Registrierung |
| `PUBLIC_URL` | öffentliche https-Adresse des Bots |
| `CORS_ORIGINS` | SharePoint-Adresse des Tenants (Herkunft der Konsole), mehrere mit Komma |
| `QUEUE_NAME` | Name der Warteschlange in der Konsole |
| `OPENING_HOURS` | z. B. `Mo-Fr 08:00-12:00,13:30-17:00; Sa 09:00-11:30`, leer = immer offen |
| `TIMEZONE` | Standard `Europe/Zurich` |
| `OVERFLOW_SECONDS`, `OVERFLOW_TARGET` | Überlauf nach Sekunden (15–3600) an Benutzer-ID, `+41…`, `combox` oder `voicemail:<Benutzer-ID>`; Ziel leer = aus |
| `CLOSED_TARGET` | Ziel ausserhalb der Öffnungszeiten (Benutzer-ID, `+41…` oder `voicemail:<Benutzer-ID>`), leer = nach der Ansage auflegen |
| `HOLD_MUSIC` | `klavier`, `arpeggio` oder `eigene` |
| `LANGUAGE`, `REGION` | Vorgabe für die Sprache der Ansagen (`de-CH` → Deutsch, `fr-CH`, `it-CH`, `en-…`) und Region für Weiterleitungen an Nummern, Standard `de-CH` / `CH`; die Sprache lässt sich in den Einstellungen ändern |

### Eigene Ansagen

WAV-Dateien (16 kHz, mono, 16 Bit PCM) unter `deploy/prompts/` haben Vorrang vor den eingebauten Ansagen:

| Datei | Wann |
|---|---|
| `begruessung.wav` | beim Eintritt in die Warteschlange |
| `geschlossen.wav` | ausserhalb der Öffnungszeiten |
| `combox.wav` | ausserhalb der Öffnungszeiten, vor der Aufnahme einer Nachricht |
| `wartemusik-eigene.wav` | mit `HOLD_MUSIC=eigene` |

Umwandeln: `ffmpeg -i ansage.mp3 -ar 16000 -ac 1 -c:a pcm_s16le begruessung.wav`

Die eingebauten Ansagen sind mit [Piper](https://github.com/rhasspy/piper) erzeugt: Deutsch mit der Stimme «Kerstin», Italienisch mit «Paola» (Stimmdaten CC0), Französisch mit «Siwis» und Englisch mit «Alba» (Stimmdaten CC BY 4.0, Universität Edinburgh). Französisch, Italienisch und Englisch heissen `begruessung-fr.wav` usw., ebenso eigene Dateien; das Sprachmenü besteht aus `menu-<sprache>-<taste>.wav`. Die Wartemusik ist selbst erzeugt und frei verwendbar (CC0).

## Betrieb

```bash
cd deploy
./ops.sh status     # Container und /health (Version, Zertifikat)
./ops.sh update     # neues Image, bei Fehler automatisch zurück
./ops.sh rollback   # vorherige Version
./ops.sh log 300    # letzte Logzeilen
```

Telefonnummern stehen im Log nur gekürzt.

### Zertifikat erneuern

Ab 30 Tagen vor Ablauf warnt der Bot täglich im Log, `/health` zeigt die verbleibenden Tage.

1. Auf dem Server neues Zertifikat erzeugen: `mv secrets secrets.alt && ./install.sh` (bestehende `.env` bleibt).
2. Neues `secrets/cert.pem` in der App-Registrierung **zusätzlich** hochladen.
3. `docker compose up -d`, Testanruf.
4. Altes Zertifikat in Entra ID löschen, `secrets.alt` entfernen.

## Schnittstelle des Bots

| Methode | Pfad | Zweck |
|---|---|---|
| `POST` | `/calling` | Benachrichtigungen der Calling-Plattform (Token-Prüfung) |
| `GET` | `/prompts/{name}.wav` | Ansagen und Wartemusik |
| `GET` | `/health`, `/version` | Zustand, Version und Änderungsprotokoll |
| `GET` | `/api/state` | Warteschlange und Tageszahlen |
| `POST` | `/api/calls/{id}/pickup` | an den angemeldeten Vermittler übergeben |
| `POST` | `/api/calls/{id}/transfer` | `{ "target": "<Benutzer-ID oder +41…>", "label": "…" }` |
| `POST` | `/api/calls/{id}/hangup` | beenden |
| `POST` | `/api/calls/{id}/voicemail` | wartenden Anrufer in die Combox schicken |
| `POST` | `/api/callbacks/{id}/done` | Rückruf als erledigt markieren |
| `GET` | `/api/callbacks/{id}/audio` | Nachricht der Combox anhören (wird protokolliert) |
| `GET`, `POST` | `/api/admin/settings` | Einstellungen lesen und speichern (nur `Vermittlung.Admin`) |
| `GET`, `POST`, `DELETE` | `/api/admin/prompts/{name}?lang=de` | Ansage einer Sprache anhören, hochladen, auf die eingebaute zurücksetzen (nur `Vermittlung.Admin`) |

`/api/…` verlangt ein Zugriffstoken für `api://<Anwendungs-ID>` mit Scope `access` und der Rolle `Vermittlung.Operator` oder `Vermittlung.Admin`; steht `amr` im Token, muss es eine MFA-Methode enthalten.

## Häufige Fragen

**Brauche ich Teams Premium oder eine kommerzielle Vermittlungskonsole?**
Nein. Nötig sind Teams Phone für die Vermittler, die kostenlose Lizenz «Teams Phone Resource Account» für die Nummer des Bots und ein Azure Bot in der kostenlosen Stufe F0.

**Funktioniert es mit Direct Routing?**
Ja, im Einsatz mit einem FreeSWITCH-SBC ([freeswitch-teams](https://github.com/mozilla0/freeswitch-teams)). Eine Nummer aus einem Calling Plan geht ebenso.

**Brauche ich einen Windows-Server für den Bot?**
Nein. Die Medien bleiben bei Microsoft (service-hosted media); der Bot steuert nur die Gespräche und läuft als kleiner Linux-Container.

**Wo liegen die Daten?**
Die Warteschlange liegt nur im Speicher des Bots. Einstellungen und hochgeladene Ansagen liegen auf dem eigenen Server unter `deploy/data/`. Kontakte, Präsenz und Kalender liest die Konsole über Microsoft Graph im Namen des angemeldeten Benutzers.

## Entwicklung

```bash
cd bot && cargo fmt --check && cargo clippy --release --all-targets -- -D warnings && cargo test --release
cd spfx && npm ci && npm run build
```

## Lizenz

AGPL-3.0, siehe [LICENSE](LICENSE).
