//! Talking to the Artemis AV website (artemis-av.com) for an account: signing
//! in, and the library Quiver keeps there. Blocking, for the account's own threads.

use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use studio_core::library::List;

/// Where accounts live, unless QUIVER_ACCOUNT_SERVER says otherwise (for testing).
pub const SERVER: &str = "https://artemis-av.com";

pub fn default_server() -> String {
    std::env::var("QUIVER_ACCOUNT_SERVER").ok().map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| s.starts_with("http")).unwrap_or_else(|| SERVER.to_string())
}

/// The largest file Quiver sends or takes (the website keeps up to 25 MB).
pub const FILE_MAX: u64 = 25 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum CloudError {
    /// The key doesn't work any more: signed out on the website, a password
    /// change, or the account's gone.
    SignedOut,
    /// No answer, or a problem on the website's side. Try again later.
    Offline(String),
    /// The library is full.
    Full(String),
    /// Anything else, with what to tell the person.
    Failed(String),
}

impl std::fmt::Display for CloudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloudError::SignedOut => write!(f, "Quiver is signed out of your Artemis AV account."),
            CloudError::Offline(m) | CloudError::Full(m) | CloudError::Failed(m) => write!(f, "{m}"),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub request: String,
    pub code: String,
    pub link: String,
    #[serde(default = "two")]
    pub interval: u64,
    #[serde(default = "fifteen_minutes")]
    pub expires_in: u64,
}

fn two() -> u64 {
    2
}

fn fifteen_minutes() -> u64 {
    900
}

#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    Waiting,
    Allowed { token: String, name: String, email: String },
    Denied,
    Expired,
}

/// The library as the website has it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Remote {
    /// None when the account has no library yet.
    pub id: Option<String>,
    pub revision: i64,
    pub list: List,
    pub updated_by: String,
}

pub enum Got {
    /// The revision Quiver asked about is still the newest.
    Unchanged,
    Library(Remote),
}

pub enum Saved {
    Done { id: String, revision: i64 },
    /// Someone else changed it first: here it is now.
    Changed(Remote),
    /// These files have to go up first.
    Missing(Vec<String>),
}

pub struct Cloud {
    pub server: String,
    agent: ureq::Agent,
}

fn agent(version: &str) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    let platform = if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    };
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .user_agent(format!("Quiver/{version} ({platform})"))
        .http_status_as_error(false)
        .build()
        .into()
}

/// The website's message in a reply, or a fallback.
fn message(v: &Value, fallback: &str) -> String {
    v.get("message").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or(fallback).to_string()
}

fn remote_from(v: &Value) -> Remote {
    Remote {
        id: v.get("id").and_then(Value::as_str).map(str::to_string),
        revision: v.get("revision").and_then(Value::as_i64).unwrap_or(0),
        list: v.get("library").filter(|l| !l.is_null()).and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default(),
        updated_by: v.get("updatedBy").and_then(Value::as_str).unwrap_or_default().to_string(),
    }
}

impl Cloud {
    pub fn new(server: &str, version: &str) -> Cloud {
        Cloud { server: server.trim_end_matches('/').to_string(), agent: agent(version) }
    }

    fn host(&self) -> String {
        self.server.split("://").nth(1).unwrap_or(&self.server).split('/').next().unwrap_or_default().to_string()
    }

    fn offline(&self, e: impl std::fmt::Display) -> CloudError {
        log::warn!("{}: {e}", self.server);
        CloudError::Offline(format!("Couldn't reach {}. Quiver will try again.", self.host()))
    }

    /// A JSON reply, sorted into what Quiver needs to know: 2xx and the
    /// replies `ok` lists come back; signed out, full and the rest are errors.
    fn json(&self, r: Result<ureq::http::Response<ureq::Body>, ureq::Error>, ok: &[u16]) -> Result<(u16, Value), CloudError> {
        let mut r = r.map_err(|e| self.offline(e))?;
        let status = r.status().as_u16();
        let v: Value = r.body_mut().with_config().limit(8 * 1024 * 1024).read_json().unwrap_or(Value::Null);
        match status {
            s if (200..300).contains(&s) || ok.contains(&s) => Ok((s, v)),
            401 => Err(CloudError::SignedOut),
            413 | 507 => Err(CloudError::Full(message(&v, "Your library is full."))),
            429 | 500..=599 => Err(CloudError::Offline(message(&v, &format!("{} is busy. Quiver will try again.", self.host())))),
            _ => Err(CloudError::Failed(message(&v, &format!("{} said no ({status}).", self.host())))),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.server)
    }

    // ----- signing in -----

    pub fn start_sign_in(&self, device: &str, platform: &str, version: &str) -> Result<Started, CloudError> {
        let r = self.agent.post(self.url("/api/quiver/sign-in")).send_json(json!({ "device": device, "platform": platform, "version": version }));
        let (_, v) = self.json(r, &[])?;
        serde_json::from_value(v).map_err(|e| CloudError::Failed(format!("{} answered in a way Quiver doesn't understand ({e}).", self.host())))
    }

    pub fn check_sign_in(&self, request: &str) -> Result<Check, CloudError> {
        let r = self.agent.post(self.url("/api/quiver/sign-in/check")).send_json(json!({ "request": request }));
        let (_, v) = self.json(r, &[])?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        Ok(match v.get("status").and_then(Value::as_str) {
            Some("waiting") => Check::Waiting,
            Some("allowed") if !text("token").is_empty() => Check::Allowed { token: text("token"), name: text("name"), email: text("email") },
            Some("denied") => Check::Denied,
            _ => Check::Expired,
        })
    }

    // ----- with a key -----

    fn bearer(token: &str) -> String {
        format!("Bearer {token}")
    }

    pub fn account(&self, token: &str) -> Result<Value, CloudError> {
        let r = self.agent.get(self.url("/api/quiver/account")).header("Authorization", Self::bearer(token)).call();
        self.json(r, &[]).map(|(_, v)| v)
    }

    pub fn sign_out(&self, token: &str) -> Result<(), CloudError> {
        let r = self.agent.post(self.url("/api/quiver/sign-out")).header("Authorization", Self::bearer(token)).send_empty();
        match self.json(r, &[]) {
            Ok(_) | Err(CloudError::SignedOut) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// The library, or Unchanged if `known` (its id and revision) is still the newest.
    pub fn library(&self, token: &str, known: Option<(&str, i64)>) -> Result<Got, CloudError> {
        let mut req = self.agent.get(self.url("/api/quiver/library")).header("Authorization", Self::bearer(token));
        if let Some((id, rev)) = known {
            req = req.query("known", rev.to_string()).query("id", id);
        }
        let (_, v) = self.json(req.call(), &[])?;
        if v.get("unchanged").and_then(Value::as_bool) == Some(true) {
            return Ok(Got::Unchanged);
        }
        Ok(Got::Library(remote_from(&v)))
    }

    /// Put a list in the account, made from revision `base` (0 for the first).
    pub fn put_library(&self, token: &str, base: i64, list: &List) -> Result<Saved, CloudError> {
        let r = self.agent.put(self.url("/api/quiver/library")).header("Authorization", Self::bearer(token)).send_json(json!({ "base": base, "library": list }));
        let (status, v) = self.json(r, &[400, 409])?;
        match status {
            409 => Ok(Saved::Changed(remote_from(&v))),
            400 if v.get("error").and_then(Value::as_str) == Some("missing-files") => {
                Ok(Saved::Missing(v.get("missing").and_then(Value::as_array).map(|a| a.iter().filter_map(|h| h.as_str().map(str::to_string)).collect()).unwrap_or_default()))
            }
            400 => Err(CloudError::Failed(message(&v, "The website turned the library down."))),
            _ => Ok(Saved::Done {
                id: v.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
                revision: v.get("revision").and_then(Value::as_i64).unwrap_or(0),
            }),
        }
    }

    /// Which of these files the library doesn't have yet.
    pub fn missing_files(&self, token: &str, hashes: &[String]) -> Result<Vec<String>, CloudError> {
        let mut missing = Vec::new();
        for chunk in hashes.chunks(1000) {
            let r = self.agent.post(self.url("/api/quiver/files/missing")).header("Authorization", Self::bearer(token)).send_json(json!({ "hashes": chunk }));
            let (_, v) = self.json(r, &[])?;
            missing.extend(v.get("missing").and_then(Value::as_array).into_iter().flatten().filter_map(|h| h.as_str().map(str::to_string)));
        }
        Ok(missing)
    }

    pub fn put_file(&self, token: &str, hash: &str, bytes: &[u8]) -> Result<(), CloudError> {
        let r = self
            .agent
            .put(self.url(&format!("/api/quiver/files/{hash}")))
            .header("Authorization", Self::bearer(token))
            .header("Content-Type", "application/octet-stream")
            .send(bytes);
        self.json(r, &[]).map(|_| ())
    }

    pub fn get_file(&self, token: &str, hash: &str) -> Result<Vec<u8>, CloudError> {
        let mut r = self
            .agent
            .get(self.url(&format!("/api/quiver/files/{hash}")))
            .header("Authorization", Self::bearer(token))
            .call()
            .map_err(|e| self.offline(e))?;
        match r.status().as_u16() {
            200 => {}
            401 => return Err(CloudError::SignedOut),
            404 => return Err(CloudError::Failed("A file is missing from your library. Quiver will send its own copy again.".into())),
            s => return Err(self.offline(format!("status {s}"))),
        }
        let bytes = r.body_mut().with_config().limit(FILE_MAX + 1024).read_to_vec().map_err(|e| self.offline(e))?;
        use sha2::Digest;
        let got: String = sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if got != hash {
            return Err(self.offline("a file arrived damaged"));
        }
        Ok(bytes)
    }
}
