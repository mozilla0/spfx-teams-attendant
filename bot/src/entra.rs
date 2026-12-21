//! Microsoft Entra ID: App-Anmeldung mit Zertifikat und Prüfung eingehender Tokens.
//!
//! - Der Bot meldet sich bei Graph nur mit Zertifikat an (private_key_jwt, RFC 7523). Kein Client-Secret.
//! - Benachrichtigungen der Calling-Plattform tragen ein Token, das gegen die veröffentlichten
//!   Schlüssel der Plattform geprüft wird (Aussteller, Zielgruppe = eigene App-ID, Ablauf).
//! - Die Konsole ruft die Schnittstelle mit einem Zugriffstoken für `api://<client-id>` auf.
//!   Geprüft werden Signatur, Aussteller, Tenant, Scope `access`, die App-Rolle und – falls im Token
//!   vorhanden – MFA (`amr`). Tokens aus SharePoint (Konsole) enthalten keinen amr-Claim.

use crate::fault::Fault;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand::RngCore;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

/// amr-Werte, die als Mehrfaktor-Anmeldung gelten
const MFA_METHODS: &[&str] = &["mfa", "ngcmfa", "fido"];

/// App-Rolle, die die Konsole bedienen darf
pub const ROLE_OPERATOR: &str = "Vermittlung.Operator";

/// App-Rolle, die zusätzlich die Einstellungen ändern darf
pub const ROLE_ADMIN: &str = "Vermittlung.Admin";

/// OpenID-Konfiguration der Calling-Plattform (Schlüssel für Benachrichtigungen)
const CALLING_OPENID: &str = "https://api.aps.skype.com/v1/.well-known/OpenIdConfiguration";
const CALLING_ISSUERS: &[&str] = &[
    "https://api.botframework.com",
    "https://graph.microsoft.com",
];

pub fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn pem_block(pem: &str, label: &str) -> Option<Vec<u8>> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = pem.find(&begin)? + begin.len();
    let stop = start + pem[start..].find(&end)?;
    let b64: String = pem[start..stop]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD.decode(b64).ok()
}

fn private_key_pem(pem: &str) -> Option<String> {
    for label in ["PRIVATE KEY", "RSA PRIVATE KEY"] {
        let begin = format!("-----BEGIN {label}-----");
        let end = format!("-----END {label}-----");
        if let (Some(s), Some(e)) = (pem.find(&begin), pem.find(&end)) {
            return Some(pem[s..e + end.len()].to_string());
        }
    }
    None
}

fn random_urlsafe(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    B64URL.encode(buf)
}

#[derive(Serialize)]
struct AssertionClaims<'a> {
    aud: &'a str,
    iss: &'a str,
    sub: &'a str,
    jti: String,
    iat: i64,
    nbf: i64,
    exp: i64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    expires_in: Option<i64>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize, Clone, Default)]
struct Jwks {
    keys: Vec<Jwk>,
}

#[derive(Deserialize, Clone)]
struct Jwk {
    kid: Option<String>,
    kty: String,
    n: Option<String>,
    e: Option<String>,
}

/// Zwischenspeicher für veröffentlichte Signaturschlüssel
struct KeyCache {
    jwks: Jwks,
    fetched: Option<Instant>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CertInfo {
    pub subject: String,
    pub not_after: i64,
    pub sha1: String,
}

impl CertInfo {
    pub fn days_left(&self) -> i64 {
        (self.not_after - chrono::Utc::now().timestamp()) / 86_400
    }
}

/// Angemeldeter Vermittler (aus dem Zugriffstoken der Konsole)
#[derive(Clone, Debug, Serialize)]
pub struct Operator {
    pub oid: String,
    pub name: String,
    pub upn: String,
    /// darf die Einstellungen ändern (Rolle Vermittlung.Admin)
    pub admin: bool,
}

#[derive(Deserialize)]
pub struct AccessClaims {
    #[serde(default)]
    pub tid: String,
    #[serde(default)]
    pub oid: String,
    #[serde(default)]
    pub scp: String,
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default)]
    pub amr: Vec<String>,
    pub name: Option<String>,
    pub upn: Option<String>,
    pub preferred_username: Option<String>,
    pub unique_name: Option<String>,
}

#[derive(Deserialize)]
struct CallingClaims {
    #[serde(default)]
    tid: Option<String>,
}

pub struct Entra {
    pub tenant_id: String,
    pub client_id: String,
    pub cert: CertInfo,
    x5t: String,
    x5t_s256: String,
    key: EncodingKey,
    http: reqwest::Client,
    app_token: Mutex<Option<(String, i64)>>,
    entra_keys: Mutex<KeyCache>,
    calling_keys: Mutex<KeyCache>,
}

impl Entra {
    /// `pem` enthält Zertifikat und privaten Schlüssel (RSA).
    pub fn new(tenant_id: String, client_id: String, pem: &str) -> Result<Self, String> {
        if !is_guid(&tenant_id) {
            return Err("ENTRA_TENANT_ID muss die Tenant-ID (GUID) sein".into());
        }
        if !is_guid(&client_id) {
            return Err("ENTRA_CLIENT_ID muss die Anwendungs-ID (GUID) sein".into());
        }
        let der =
            pem_block(pem, "CERTIFICATE").ok_or("Kein Zertifikat in der PEM-Datei gefunden")?;
        let key_pem =
            private_key_pem(pem).ok_or("Kein privater Schlüssel in der PEM-Datei gefunden")?;
        let key = EncodingKey::from_rsa_pem(key_pem.as_bytes())
            .map_err(|e| format!("Privater Schlüssel nicht lesbar (RSA erwartet): {e}"))?;
        let (_, x509) = x509_parser::parse_x509_certificate(&der)
            .map_err(|e| format!("Zertifikat ungültig: {e}"))?;
        let cert = CertInfo {
            subject: x509.subject().to_string(),
            not_after: x509.validity().not_after.timestamp(),
            sha1: Sha1::digest(&der)
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect(),
        };
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        let empty = || {
            Mutex::new(KeyCache {
                jwks: Jwks::default(),
                fetched: None,
            })
        };
        Ok(Self {
            tenant_id,
            client_id,
            cert,
            x5t: B64URL.encode(Sha1::digest(&der)),
            x5t_s256: B64URL.encode(Sha256::digest(&der)),
            key,
            http,
            app_token: Mutex::new(None),
            entra_keys: empty(),
            calling_keys: empty(),
        })
    }

    fn token_url(&self) -> String {
        format!(
            "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
            self.tenant_id
        )
    }

    /// Client Assertion: mit dem privaten Schlüssel signiertes JWT, x5t = Fingerabdruck des Zertifikats.
    pub fn client_assertion(&self) -> Result<String, String> {
        let mut header = Header::new(Algorithm::RS256);
        header.typ = Some("JWT".into());
        header.x5t = Some(self.x5t.clone());
        header.x5t_s256 = Some(self.x5t_s256.clone());
        let now = chrono::Utc::now().timestamp();
        let aud = self.token_url();
        let claims = AssertionClaims {
            aud: &aud,
            iss: &self.client_id,
            sub: &self.client_id,
            jti: random_urlsafe(16),
            iat: now,
            nbf: now - 30,
            exp: now + 300,
        };
        jsonwebtoken::encode(&header, &claims, &self.key).map_err(|e| e.to_string())
    }

    /// App-Token für Microsoft Graph, zwischengespeichert bis kurz vor Ablauf.
    pub async fn graph_token(&self) -> Result<String, String> {
        let mut cached = self.app_token.lock().await;
        let now = chrono::Utc::now().timestamp();
        if let Some((t, exp)) = cached.as_ref() {
            if *exp - 300 > now {
                return Ok(t.clone());
            }
        }
        let assertion = self.client_assertion()?;
        let res = self
            .http
            .post(self.token_url())
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", self.client_id.as_str()),
                ("scope", "https://graph.microsoft.com/.default"),
                (
                    "client_assertion_type",
                    "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
                ),
                ("client_assertion", assertion.as_str()),
            ])
            .send()
            .await
            .map_err(|e| format!("Entra ID nicht erreichbar: {e}"))?;
        let body: TokenResponse = res
            .json()
            .await
            .map_err(|e| format!("Ungültige Antwort von Entra ID: {e}"))?;
        if let Some(err) = body.error {
            let desc = body.error_description.unwrap_or_default();
            return Err(format!(
                "Entra ID: {err} {}",
                desc.lines().next().unwrap_or("")
            ));
        }
        let token = body
            .access_token
            .ok_or("Entra ID hat kein Token geliefert")?;
        *cached = Some((token.clone(), now + body.expires_in.unwrap_or(3600)));
        Ok(token)
    }

    /// In welchen der angegebenen Gruppen ist der Benutzer Mitglied (auch verschachtelt)?
    /// Graph `checkMemberGroups`, höchstens 20 Gruppen pro Abfrage.
    pub async fn member_groups(
        &self,
        oid: &str,
        groups: &std::collections::BTreeSet<String>,
    ) -> Result<std::collections::BTreeSet<String>, String> {
        if !is_guid(oid) {
            return Err("Benutzer-ID ungültig".into());
        }
        let token = self.graph_token().await?;
        let all: Vec<&String> = groups.iter().collect();
        let mut found = std::collections::BTreeSet::new();
        for chunk in all.chunks(20) {
            let res = self
                .http
                .post(format!(
                    "https://graph.microsoft.com/v1.0/users/{oid}/checkMemberGroups"
                ))
                .bearer_auth(&token)
                .json(&serde_json::json!({ "groupIds": chunk }))
                .send()
                .await
                .map_err(|e| format!("Graph nicht erreichbar: {e}"))?;
            if !res.status().is_success() {
                return Err(format!("Graph {}", res.status()));
            }
            let v: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;
            for g in v["value"].as_array().into_iter().flatten() {
                if let Some(g) = g.as_str() {
                    found.insert(g.to_lowercase());
                }
            }
        }
        Ok(found)
    }

    async fn fetch_json<T: DeserializeOwned>(&self, url: &str) -> Result<T, String> {
        self.http
            .get(url)
            .send()
            .await
            .map_err(|e| format!("{url} nicht erreichbar: {e}"))?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| format!("{url}: ungültige Antwort: {e}"))
    }

    /// Schlüssel holen; neu laden, wenn älter als 12 h oder die Schlüssel-ID unbekannt ist
    /// (höchstens alle 5 Minuten).
    async fn keys(&self, calling: bool, kid: &str) -> Result<Jwks, String> {
        let cache = if calling {
            &self.calling_keys
        } else {
            &self.entra_keys
        };
        let mut c = cache.lock().await;
        let known = c.jwks.keys.iter().any(|k| k.kid.as_deref() == Some(kid));
        let age = c.fetched.map(|t| t.elapsed());
        let stale = age.is_none_or(|a| a > Duration::from_secs(12 * 3600));
        let may_refresh = age.is_none_or(|a| a > Duration::from_secs(300));
        if stale || (!known && may_refresh) {
            let url = if calling {
                #[derive(Deserialize)]
                struct OpenId {
                    jwks_uri: String,
                }
                let cfg: OpenId = self.fetch_json(CALLING_OPENID).await?;
                cfg.jwks_uri
            } else {
                format!(
                    "https://login.microsoftonline.com/{}/discovery/v2.0/keys",
                    self.tenant_id
                )
            };
            c.jwks = self.fetch_json(&url).await?;
            c.fetched = Some(Instant::now());
        }
        Ok(c.jwks.clone())
    }

    async fn verify<T: DeserializeOwned>(
        &self,
        token: &str,
        calling: bool,
        aud: &[String],
        iss: &[String],
    ) -> Result<T, String> {
        let header =
            jsonwebtoken::decode_header(token).map_err(|e| format!("Token ungültig: {e}"))?;
        if header.alg != Algorithm::RS256 {
            return Err("Token: unerwarteter Algorithmus".into());
        }
        let kid = header.kid.ok_or("Token ohne Schlüssel-ID")?;
        let jwks = self.keys(calling, &kid).await?;
        verify_with(token, &jwks, &kid, aud, iss)
    }

    /// Prüft das Token einer Benachrichtigung der Calling-Plattform.
    pub async fn verify_callback(&self, auth_header: Option<&str>) -> Result<(), String> {
        let token = bearer(auth_header).ok_or("Benachrichtigung ohne Token")?;
        let iss: Vec<String> = CALLING_ISSUERS.iter().map(|s| s.to_string()).collect();
        let claims: CallingClaims = self
            .verify(token, true, std::slice::from_ref(&self.client_id), &iss)
            .await?;
        if let Some(tid) = claims.tid {
            if !tid.eq_ignore_ascii_case(&self.tenant_id) {
                return Err("Benachrichtigung aus fremdem Tenant".into());
            }
        }
        Ok(())
    }

    /// Prüft das Zugriffstoken der Konsole und liefert den Vermittler.
    pub async fn verify_operator(&self, auth_header: Option<&str>) -> Result<Operator, Fault> {
        let token =
            bearer(auth_header).ok_or_else(|| Fault::with("auth.token", &[&"nicht angemeldet"]))?;
        let aud = vec![self.client_id.clone(), format!("api://{}", self.client_id)];
        let iss = vec![
            format!("https://login.microsoftonline.com/{}/v2.0", self.tenant_id),
            format!("https://sts.windows.net/{}/", self.tenant_id),
        ];
        let claims: AccessClaims = self
            .verify(token, false, &aud, &iss)
            .await
            .map_err(|e| Fault::with("auth.token", &[&e]))?;
        check_operator(&self.tenant_id, claims)
    }
}

fn bearer(h: Option<&str>) -> Option<&str> {
    let h = h?.trim();
    let (scheme, token) = h.split_once(' ')?;
    if scheme.eq_ignore_ascii_case("bearer") && !token.trim().is_empty() {
        Some(token.trim())
    } else {
        None
    }
}

fn verify_with<T: DeserializeOwned>(
    token: &str,
    jwks: &Jwks,
    kid: &str,
    aud: &[String],
    iss: &[String],
) -> Result<T, String> {
    let jwk = jwks
        .keys
        .iter()
        .find(|k| k.kid.as_deref() == Some(kid) && k.kty == "RSA")
        .ok_or("Signaturschlüssel des Tokens unbekannt")?;
    let key = DecodingKey::from_rsa_components(
        jwk.n.as_deref().ok_or("Schlüssel ohne Modulus")?,
        jwk.e.as_deref().ok_or("Schlüssel ohne Exponent")?,
    )
    .map_err(|e| e.to_string())?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(aud);
    validation.set_issuer(iss);
    validation.leeway = 120;
    jsonwebtoken::decode::<T>(token, &key, &validation)
        .map(|d| d.claims)
        .map_err(|e| format!("Token abgelehnt: {e}"))
}

/// Tenant, Scope, MFA und Rolle prüfen.
pub fn check_operator(tenant_id: &str, c: AccessClaims) -> Result<Operator, Fault> {
    if !c.tid.eq_ignore_ascii_case(tenant_id) {
        return Err(Fault::new("auth.tenant"));
    }
    if !is_guid(&c.oid) {
        return Err(Fault::new("auth.user"));
    }
    if !c.scp.split(' ').any(|s| s == "access") {
        return Err(Fault::new("auth.scope"));
    }
    let upn = c
        .preferred_username
        .or(c.upn)
        .or(c.unique_name)
        .unwrap_or_default();
    // Tokens, die SharePoint für die Konsole holt (AadHttpClient), enthalten keinen amr-Claim.
    // Fehlt amr ganz, gilt die MFA der Anmeldung am Tenant (z. B. Security Defaults).
    // Ist amr vorhanden, muss eine MFA-Methode darin stehen.
    if !c.amr.is_empty() && !c.amr.iter().any(|m| MFA_METHODS.contains(&m.as_str())) {
        return Err(Fault::with("auth.mfa", &[&c.amr.join(", ")]));
    }
    let admin = c.roles.iter().any(|r| r == ROLE_ADMIN);
    if !admin && !c.roles.iter().any(|r| r == ROLE_OPERATOR) {
        return Err(Fault::new("auth.role"));
    }
    Ok(Operator {
        admin,
        name: c.name.unwrap_or_else(|| upn.clone()),
        upn,
        oid: c.oid,
    })
}

/// Liste der Schlüssel für Tests
#[cfg(test)]
fn jwks_from(map: std::collections::HashMap<&str, (&str, &str)>) -> Jwks {
    Jwks {
        keys: map
            .into_iter()
            .map(|(kid, (n, e))| Jwk {
                kid: Some(kid.into()),
                kty: "RSA".into(),
                n: Some(n.into()),
                e: Some(e.into()),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_KEY: &str = include_str!("../tests/test-key.pem");
    const TEST_CERT: &str = include_str!("../tests/test-cert.pem");
    const TENANT: &str = "11111111-2222-3333-4444-555555555555";
    const CLIENT: &str = "66666666-7777-8888-9999-000000000000";
    const USER: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

    fn entra() -> Entra {
        Entra::new(
            TENANT.into(),
            CLIENT.into(),
            &format!("{TEST_CERT}\n{TEST_KEY}"),
        )
        .unwrap()
    }

    fn claims(amr: &[&str], roles: &[&str], scp: &str) -> AccessClaims {
        AccessClaims {
            tid: TENANT.into(),
            oid: USER.into(),
            scp: scp.into(),
            roles: roles.iter().map(|s| s.to_string()).collect(),
            amr: amr.iter().map(|s| s.to_string()).collect(),
            name: Some("Test".into()),
            upn: None,
            preferred_username: Some("test@example.ch".into()),
            unique_name: None,
        }
    }

    #[test]
    fn rejects_bad_config() {
        assert!(Entra::new("x".into(), CLIENT.into(), TEST_CERT).is_err());
        assert!(Entra::new(TENANT.into(), CLIENT.into(), TEST_CERT).is_err());
        assert!(entra().cert.sha1.len() == 40);
    }

    #[test]
    fn operator_checks() {
        assert!(
            check_operator(TENANT, claims(&["pwd", "mfa"], &[ROLE_OPERATOR], "access")).is_ok()
        );
        assert!(check_operator(TENANT, claims(&["pwd"], &[ROLE_OPERATOR], "access")).is_err());
        // Token aus SharePoint ohne amr: Rolle, Scope und Tenant genügen
        assert!(check_operator(TENANT, claims(&[], &[ROLE_OPERATOR], "access")).is_ok());
        assert!(check_operator(TENANT, claims(&[], &["Andere"], "access")).is_err());
        let op = check_operator(TENANT, claims(&["mfa"], &[ROLE_OPERATOR], "access")).unwrap();
        assert!(!op.admin);
        let ad = check_operator(TENANT, claims(&["mfa"], &[ROLE_ADMIN], "access")).unwrap();
        assert!(ad.admin);
        assert!(check_operator(TENANT, claims(&["mfa"], &["Andere"], "access")).is_err());
        assert!(check_operator(
            TENANT,
            claims(&["mfa"], &[ROLE_OPERATOR], "user_impersonation")
        )
        .is_err());
        let mut c = claims(&["mfa"], &[ROLE_OPERATOR], "access");
        c.tid = "99999999-2222-3333-4444-555555555555".into();
        assert!(check_operator(TENANT, c).is_err());
    }

    #[test]
    fn bearer_header() {
        assert_eq!(bearer(Some("Bearer abc")), Some("abc"));
        assert_eq!(bearer(Some("bearer  abc ")), Some("abc"));
        assert_eq!(bearer(Some("Basic abc")), None);
        assert_eq!(bearer(None), None);
    }

    #[test]
    fn signed_token_roundtrip() {
        // Mit dem Testschlüssel signieren und über die öffentlichen Komponenten prüfen
        let e = entra();
        let jwt = e.client_assertion().unwrap();
        let header = jsonwebtoken::decode_header(&jwt).unwrap();
        assert_eq!(header.x5t.as_deref(), Some(e.x5t.as_str()));
        let pubkey = include_str!("../tests/test-pub.pem");
        let key = DecodingKey::from_rsa_pem(pubkey.as_bytes()).unwrap();
        let mut v = Validation::new(Algorithm::RS256);
        v.set_audience(&[e.token_url()]);
        assert!(jsonwebtoken::decode::<serde_json::Value>(&jwt, &key, &v).is_ok());
        // Unbekannte Schlüssel-ID wird abgelehnt
        let jwks = jwks_from(std::collections::HashMap::from([("x", ("AQAB", "AQAB"))]));
        let r: Result<serde_json::Value, _> =
            verify_with(&jwt, &jwks, "y", &[CLIENT.into()], &["i".into()]);
        assert!(r.is_err());
    }
}
