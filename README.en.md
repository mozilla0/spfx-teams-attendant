# Attendant console for Microsoft Teams

[Deutsch](README.md) · **English**

An open-source attendant console (operator console) for Microsoft Teams, built from a Teams app and a telephony bot of its own. Calls to a number, such as the main number, go into a queue. The attendant sees them in Teams, picks them up or transfers them directly. Contacts with presence and calendar are shown alongside.

Everything runs in Microsoft Teams. The number can come through Direct Routing (your own SBC) or a Calling Plan. No Windows server is needed: the bot uses service-hosted media and runs as a small Rust container.

The console and settings are available in German, English, French and Italian (language from Teams). The built-in announcements come in the same four languages; the settings choose which one applies.

![Console: queue, selected call, contacts with presence and calendar](docs/screenshots/konsole.png)

*Console with sample data: queue on the left, selected call in the middle, contacts with Teams presence and calendar on the right.*

```
Caller ──► number on the resource account ──► bot (this repo, bot/)
                                                │  queue, greeting, hold music,
                                                │  overflow, opening hours
                                                ▼
                 Console (SPFx web part in Teams) ──► "Annehmen" (pick up) / "Weiterleiten" (transfer)
                                                     │
                            Attendant's Teams ◄──────┘  or colleague / phone number
```

| Part | Folder | Technology |
|---|---|---|
| Telephony bot | `bot/` | Rust (axum), Microsoft Graph Calling API with service-hosted media |
| Console | `spfx/` | SPFx 1.24 (React), as a personal Teams app and as a web part |
| Teams app package | `teams/` | Manifest 1.25 for the console |
| Operations | `deploy/` | Docker Compose, `install.sh`, `ops.sh` |
| Setup | `scripts/setup.ps1` | Entra ID, resource account, number, tenant properties |

## Features

- **Queue:** greeting, then hold music in a loop. The console shows number, name (from the directory, if known), domestic/international and waiting time.
- **Pick up:** the call rings in the attendant's Teams. Hold, consultation and transfer are then done directly in the Teams call.
- **Transfer directly** from the queue to a contact (Teams) or a phone number, **hang up**.
- **Overflow** after a configurable waiting time to a user or a number.
- **Opening hours:** outside them an announcement plays, then the call is forwarded (e.g. to a voicemail number) or ended.
- **Contacts:** search, favourites, presence from Teams, today's busy times. Filter chips by department or Entra group/team, set under Settings › Contact groups (without entries: the five largest departments).
- **Several queues:** one queue per resource account (number), each with its own languages, opening hours, holidays, overflow and behaviour outside opening hours, e.g. one per branch. The console shows them together or filtered.
- **Language menu:** if a queue has several languages, the caller chooses with a key ("Pour le français, appuyez sur le 1 …"). Without a key the first language applies after 20 seconds.
- **Voicemail:** outside opening hours the caller can leave a message (up to 2 minutes, end with # or silence).
- **Callback list** (own tab): callers who hung up in the queue and voicemail messages. Listen, call back in Teams with one click, mark as done. If the caller is connected later, the entry is closed automatically. Entries and messages are deleted after 30 days.
- **Access per queue:** each queue can have Entra groups; only their members see its calls, callbacks and daily figures and may handle them. Supervisor groups (e.g. management) and the role `Vermittlung.Admin` see all. The bot checks membership (nested too) and rejects actions on other queues.
- **Status bar:** when a queue is selected (or only one is visible): open until or closed until, number, overflow and how many in the team are available.
- **Transfers:** quick targets per queue (person, number or another queue), move a call to another queue (the displayed waiting time keeps running), send the caller to voicemail. Overflow and the after-hours target can also be another queue.
- **Known numbers:** the console shows how often a number called in the last 30 days (stored only as a hash).
- **Design:** dark or light scheme, accent and header colour, square corners, own fonts and logo (files on the same SharePoint environment) in the web part properties; for the Teams app via the tenant property `VermittlungDesign`. Language selectable by hand (Auto, DE, FR, IT, EN).
- **Alert sound:** for new calls and every 30 seconds while someone is waiting; can be switched on and off in the console header.
- **Daily figures:** picked up, transferred, overflow, abandoned, closed, messages.
- **Settings in the console** (role `Vermittlung.Admin` only): queue name, opening hours per weekday, holidays, overflow and target outside opening hours (contact or number), hold music, upload and play your own announcements (WAV, MP3, M4A, OGG, FLAC – the bot converts them).

### Platform limits

The bot only controls the call while it runs between caller and bot. Microsoft allows transfers out of a group call only between Teams users of the same tenant, and to phone numbers only from a call with the resource account. That is why "pick up" hands the whole call over to the attendant. Hold and consultation from the console are planned for a later version and need to be tested in production first.

Further limits:
- The queue lives in the bot's memory: a restart does not end waiting calls, but they disappear from the console.
- Presence arrives with a delay of a few seconds.
- If a transfer fails, Microsoft sometimes reports it only after about 30 seconds. After 60 seconds without a result at the latest, the call goes back to the queue and the console shows a notice.
- With Direct Routing, Teams sends the SBC a REFER without a user part when transferring to a Teams user. The SBC must be able to handle that ([freeswitch-teams](https://github.com/mozilla0/freeswitch-teams) 0.14.1 or later).

## Setup

### 1. App registration in Entra ID

1. New app registration named **"Vermittlung"** (the name must be exactly this, the console requests its permission under this name), accounts in this organizational directory only.
2. **Do not create a client secret.** The bot signs in with a certificate only (step 2).
3. The API scope `access`, the app roles `Vermittlung.Operator` and `Vermittlung.Admin` and the Graph permissions `Calls.Initiate.All`, `Calls.JoinGroupCall.All`, `Calls.AccessMedia.All` (voicemail) as well as `GroupMember.Read.All` and `User.ReadBasic.All` (access per queue) are set by `scripts/setup.ps1` (step 4).
4. MFA: the token SharePoint obtains for the console contains no `amr` claim. The bot accepts it with tenant, scope and role; MFA comes from the sign-in to the tenant (security defaults or Conditional Access). If a token contains `amr` without an MFA method, the bot rejects it.
5. App logo: upload `assets/entra-app-logo.png` under "Branding & properties" (215 × 215 px).

### 2. Bot on the server

Requirements: Docker, a reverse proxy with TLS and a public address, e.g. `https://vermittlung.example.com`. Microsoft calls `/calling` (notifications) and `/prompts/…` (announcements) through it. The bot validates every notification using the signed token of the calling platform, so do not put an additional login page in front of this address.

```bash
git clone https://github.com/mozilla0/spfx-teams-attendant.git
cd spfx-teams-attendant/deploy
./install.sh
```

`install.sh` asks for tenant ID, application ID, address and SharePoint address and creates `.env`. It also creates the certificate `secrets/entra.pem` (RSA 3072, valid for 2 years) and shows the public part `secrets/cert.pem` with its SHA-1 thumbprint. Upload this part in the app registration under "Certificates & secrets". The private key never leaves the server.

The reverse proxy forwards `https://vermittlung.example.com` to `http://127.0.0.1:8085` (port via `BOT_PORT`).

### 3. Azure Bot (calling)

The bot needs a registration in Azure Bot Service with the Teams channel enabled for calls. The free tier F0 is enough.

The easiest way is the template in `deploy/azure/` (Bicep or ARM, same content). Names follow the Cloud Adoption Framework (`<type>-<workload>-<environment>-<region>-<instance>`), e.g. `rg-vermittlung-prod-chn-001` and `bot-vermittlung-prod-chn-001`:

```bash
az group create -n rg-vermittlung-prod-chn-001 -l switzerlandnorth --tags workload=vermittlung environment=prod
az deployment group create -g rg-vermittlung-prod-chn-001 -f deploy/azure/bot.bicep \
  -p appId=<application-id> botUrl=https://vermittlung.example.com
```

Without Bicep: `-f deploy/azure/azuredeploy.json` with the same parameters, or load the file in the portal under "Custom deployment".

By hand:

```bash
az bot create -g <resource-group> -n vermittlung-bot --app-type SingleTenant \
  --appid <application-id> --tenant-id <tenant-id> --sku F0
az bot msteams create -g <resource-group> -n vermittlung-bot \
  --enable-calling true --calling-web-hook https://vermittlung.example.com/calling
```

In the portal: Azure Bot → Channels → Microsoft Teams → Calling → "Enable calling", webhook `https://vermittlung.example.com/calling`.

### 4. Resource account, number, roles

PowerShell 7 with the modules `Microsoft.Graph.Authentication`, `MicrosoftTeams` and, for the last step, `PnP.PowerShell`:

```powershell
./scripts/setup.ps1 -ClientId <application-id> `
  -ResourceAccountUpn vermittlung@contoso.com `
  -PhoneNumber +41441234567 -VoiceRoutingPolicy "<policy>" `
  -OperatorGroupId <group-id> -AdminGroupId <group-id>

# new PowerShell session:
./scripts/setup.ps1 -ClientId <application-id> -ResourceAccountUpn vermittlung@contoso.com -SkipEntra -SkipTeams `
  -AppCatalogUrl https://contoso.sharepoint.com/sites/appcatalog `
  -BotUrl https://vermittlung.example.com -PnPClientId <pnp-app-id>
```

The script:
- completes the app registration (scope, roles, Graph permissions with consent);
- assigns the roles to the groups of attendants and admins;
- links the resource account to the app;
- assigns the free "Microsoft Teams Phone Resource Account" licence;
- sets the Direct Routing number and the voice routing policy;
- sets the tenant properties `VermittlungBotUrl` and `VermittlungApiResource` for the Teams app.

If `Set-PnPStorageEntity` reports "Access is denied", the account lacks rights on the app catalog: add it as site collection administrator and allow custom scripts (connected to the admin center):

```powershell
Set-PnPTenantSite -Identity https://contoso.sharepoint.com/sites/appcatalog -Owners "admin@contoso.onmicrosoft.com"
Set-PnPTenantSite -Identity https://contoso.sharepoint.com/sites/appcatalog -DenyAddAndCustomizePages:$false
```

The script can run several times. If Teams cannot assign the number yet because the licence has not been provisioned, run it again after about 15 minutes.

The script sets the tenant properties (`-AppCatalogUrl`, `-BotUrl`, `-PnPClientId`) in a separate run with `-SkipEntra -SkipTeams` in a **new PowerShell session**: PnP.PowerShell crashes when the Graph or Teams modules are loaded in the same session.

### 5. Console

1. Upload `spfx-teams-attendant.sppkg` (from GitHub Actions or `cd spfx && npm run build`) to the app catalog and deploy it tenant-wide.
2. SharePoint admin center → Advanced → API access: approve the requests for Microsoft Graph (`User.Read.All`, `Presence.Read.All`, `Calendars.ReadBasic`, `GroupMember.Read.All`) and "Vermittlung / access".
3. Upload `teams/TeamsSPFxApp.zip` in the Teams admin center and pin it for the attendants with a setup policy.

As a web part on a SharePoint page, bot address and API can also be set in the web part properties. These take precedence over the tenant properties.

## Settings and roles

| Role | Allowed to |
|---|---|
| `Vermittlung.Operator` | use the console: pick up, transfer, hang up |
| `Vermittlung.Admin` | additionally the "Einstellungen" (settings) tab |

![Settings: queue, opening hours, holidays, announcements and hold music](docs/screenshots/einstellungen.png)

*"Einstellungen" (settings) tab with sample data, only for `Vermittlung.Admin`.*

Roles are assigned in Entra ID under Enterprise applications → "Vermittlung" → Users and groups, or with `setup.ps1 -OperatorGroupId … -AdminGroupId …`. Roles only take effect with a new token. SharePoint keeps the console's token for up to an hour, even after signing out of Teams and back in; a private browser window helps to check.

The values in `deploy/.env` are the defaults (one queue for all calls). Once settings are saved in the console, `deploy/data/settings.json` applies; uploaded announcements are stored in `deploy/data/prompts/`, the callback list in `deploy/data/callbacks.json`, voicemail messages in `deploy/data/voicemail/`. Include everything in your backups; the messages are personal data.

### Several queues

1. Create a resource account for each number and link it to the app (`setup.ps1 -ResourceAccountUpn … -PhoneNumber …`, one run per account).
2. Call the number once: the bot remembers the account and it appears in the list under Settings › Resource account. Alternatively enter the object ID (`(Get-CsOnlineApplicationInstance -Identity account@contoso.com).ObjectId`).
3. In the settings choose "+ queue", pick the account, set languages and hours, save.

Calls to an account without its own queue go to the queue with "All other calls".

### Access per queue (e.g. locations)

- Under Settings › Queue › Access choose the groups that handle it. Without a group all operators see the queue.
- Under Settings › Supervision the groups that see all queues.
- Memberships are cached for five minutes and checked again right after the settings are saved.
- Targets in other queues are written `queue:<id>` (quick targets, overflow, after hours). A call is moved at most three times.

### Design for the Teams app

Teams has no web part properties. There the tenant property `VermittlungDesign` (JSON) applies, e.g.:

```powershell
Set-PnPStorageEntity -Key VermittlungDesign -Value '{"scheme":"light","accent":"#0a6fb7","header":"#1a1a1a","square":true,"title":"Switchboard","logoUrl":"/sites/assets/SiteAssets/logo.svg","fontUrl":"/sites/assets/SiteAssets/text.woff2"}'
```

Fields: `scheme` (`dark`/`light`), `accent`, `header` (#RRGGBB), `square`, `title`, `logoUrl`, `font`, `fontUrl`, `headFont`, `headFontUrl`. Logo and fonts only from the same SharePoint environment; accent colours that are too light or too dark are adjusted for readability.

## Configuration (`deploy/.env`)

| Variable | Meaning |
|---|---|
| `ENTRA_TENANT_ID`, `ENTRA_CLIENT_ID` | tenant and app registration |
| `PUBLIC_URL` | public https address of the bot |
| `CORS_ORIGINS` | SharePoint address of the tenant (origin of the console), several separated by commas |
| `QUEUE_NAME` | name of the queue in the console |
| `OPENING_HOURS` | e.g. `Mo-Fr 08:00-12:00,13:30-17:00; Sa 09:00-11:30` (German weekday abbreviations), empty = always open |
| `TIMEZONE` | default `Europe/Zurich` |
| `OVERFLOW_SECONDS`, `OVERFLOW_TARGET` | overflow after seconds (15–3600) to a user ID or `+41…`; empty target = off |
| `CLOSED_TARGET` | target outside opening hours, empty = hang up after the announcement |
| `HOLD_MUSIC` | `klavier`, `arpeggio` or `eigene` (your own file) |
| `LANGUAGE`, `REGION` | default language of the announcements (`de-CH` → German, `fr-CH`, `it-CH`, `en-…`) and region for transfers to numbers, default `de-CH` / `CH`; the language can be changed in the settings |

### Your own announcements

WAV files (16 kHz, mono, 16-bit PCM) in `deploy/prompts/` take precedence over the built-in announcements. Uploading in the settings tab is easier:

| File | When |
|---|---|
| `begruessung.wav` | when entering the queue (greeting) |
| `geschlossen.wav` | outside opening hours |
| `combox.wav` | outside opening hours, before recording a message (voicemail) |
| `wartemusik-eigene.wav` | with `HOLD_MUSIC=eigene` |

Convert: `ffmpeg -i announcement.mp3 -ar 16000 -ac 1 -c:a pcm_s16le begruessung.wav`

The built-in announcements are generated with [Piper](https://github.com/rhasspy/piper): German with the voice "Kerstin", Italian with "Paola" (voice data CC0), French with "Siwis" and English with "Alba" (voice data CC BY 4.0, University of Edinburgh). French, Italian and English are named `begruessung-fr.wav` etc., and so are your own files; the language menu consists of `menu-<language>-<key>.wav`. The hold music is generated for this project and free to use (CC0).

## Operations

```bash
cd deploy
./ops.sh status     # containers and /health (version, certificate)
./ops.sh update     # new image, automatic rollback on failure
./ops.sh rollback   # previous version
./ops.sh log 300    # last log lines
```

Phone numbers appear only truncated in the log.

### Renewing the certificate

From 30 days before expiry the bot logs a daily warning, `/health` shows the remaining days.

1. Create a new certificate on the server: `mv secrets secrets.alt && ./install.sh` (the existing `.env` is kept).
2. Upload the new `secrets/cert.pem` to the app registration **in addition** to the old one.
3. `docker compose up -d`, test call.
4. Delete the old certificate in Entra ID, remove `secrets.alt`.

## Bot API

| Method | Path | Purpose |
|---|---|---|
| `POST` | `/calling` | notifications from the calling platform (token validation) |
| `GET` | `/prompts/{name}.wav` | announcements and hold music |
| `GET` | `/health`, `/version` | status, version and changelog |
| `GET` | `/api/state` | queue and daily figures |
| `POST` | `/api/calls/{id}/pickup` | hand over to the signed-in attendant |
| `POST` | `/api/calls/{id}/transfer` | `{ "target": "<user ID or +41…>", "label": "…" }` |
| `POST` | `/api/calls/{id}/hangup` | end the call |
| `POST` | `/api/calls/{id}/voicemail` | send a waiting caller to voicemail |
| `POST` | `/api/callbacks/{id}/done` | mark a callback as done |
| `GET` | `/api/callbacks/{id}/audio` | listen to a voicemail message (logged) |
| `GET`, `POST` | `/api/admin/settings` | read and save settings (`Vermittlung.Admin` only) |
| `GET`, `POST`, `DELETE` | `/api/admin/prompts/{name}?lang=de` | play, upload or reset an announcement in one language (`Vermittlung.Admin` only) |

`/api/…` requires an access token for `api://<application-id>` with scope `access` and the role `Vermittlung.Operator` or `Vermittlung.Admin`; if the token contains `amr`, it must include an MFA method.

## FAQ

**Do I need a Teams Premium licence or a commercial attendant console?**
No. You need Teams Phone for the attendants, the free Teams Phone Resource Account licence for the bot's number, and an Azure Bot on the free tier F0.

**Does it work with Direct Routing?**
Yes, it is used in production with a FreeSWITCH SBC ([freeswitch-teams](https://github.com/mozilla0/freeswitch-teams)). A Calling Plan number works as well.

**Do I need a Windows server for the bot?**
No. Media stays with Microsoft (service-hosted media); the bot only controls the calls and runs as a small Linux container.

**Where are the call data stored?**
The queue lives only in the bot's memory. Settings and uploaded announcements are stored on your own server in `deploy/data/`. The console reads contacts, presence and calendars through Microsoft Graph on behalf of the signed-in user.

## Development

```bash
cd bot && cargo fmt --check && cargo clippy --release --all-targets -- -D warnings && cargo test --release
cd spfx && npm ci && npm run build
```

## License

AGPL-3.0, see [LICENSE](LICENSE).
