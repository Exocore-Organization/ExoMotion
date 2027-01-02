//! Fixed-origin ElevenLabs HTTPS client. No arbitrary URLs, no key logging,
//! no redirects, no automatic regeneration or key rotation.
use super::store::{self, Profile, MAX_CHARS};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
const BASE: &str = "https://api.elevenlabs.io";
const MAX_JSON: u64 = 2 * 1024 * 1024;
const MAX_AUDIO_JSON: u64 = 8 * 1024 * 1024;
const MAX_AUDIO: usize = 5 * 1024 * 1024;
const MODELS: &[&str] = &[
    "eleven_v4",
    "eleven_v4_turbo",
    "eleven_v3",
    "eleven_v3_conversational",
    "eleven_multilingual_v2",
    "eleven_flash_v2_5",
    "eleven_turbo_v2_5",
];

pub fn supported_model(id: &str) -> bool {
    MODELS.contains(&id)
}

#[derive(Clone, Debug, Serialize)]
pub struct Quota {
    pub tier: String,
    pub used: u64,
    pub limit: u64,
    pub remaining: u64,
    pub overage_disabled: bool,
    pub next_reset_unix: Option<u64>,
    pub next_reset_local: Option<String>,
}
#[derive(Deserialize)]
struct Subscription {
    tier: String,
    character_count: u64,
    character_limit: u64,
    next_character_count_reset_unix: Option<u64>,
    max_credit_limit_extension: Option<Value>,
    allowed_to_extend_character_limit: Option<bool>,
    can_extend_character_limit: Option<bool>,
}
impl From<Subscription> for Quota {
    fn from(s: Subscription) -> Self {
        let overage_disabled = match s.max_credit_limit_extension {
            Some(Value::Number(ref n)) if n.as_u64() == Some(0) => true,
            Some(_) => s.can_extend_character_limit == Some(false),
            None => {
                s.allowed_to_extend_character_limit == Some(false)
                    || s.can_extend_character_limit == Some(false)
            }
        };
        Self {
            overage_disabled,
            tier: safe_label(&s.tier, 40),
            used: s.character_count,
            limit: s.character_limit,
            remaining: s.character_limit.saturating_sub(s.character_count),
            next_reset_unix: s.next_character_count_reset_unix,
            next_reset_local: s.next_character_count_reset_unix.map(reset_label),
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub gender: Option<String>,
    pub age: Option<String>,
    pub language: Option<String>,
    pub verified_languages: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct VoicesPage {
    pub voices: Vec<Voice>,
    pub next_page_token: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub languages: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Alignment {
    pub characters: Vec<String>,
    pub character_start_times_seconds: Vec<f64>,
    pub character_end_times_seconds: Vec<f64>,
}
impl Alignment {
    fn valid(&self) -> bool {
        let n = self.characters.len();
        n > 0
            && n <= MAX_CHARS * 4
            && n == self.character_start_times_seconds.len()
            && n == self.character_end_times_seconds.len()
            && self
                .characters
                .iter()
                .all(|c| !c.is_empty() && c.len() <= 24)
            && self
                .character_start_times_seconds
                .windows(2)
                .all(|w| w[0] <= w[1])
            && self
                .character_end_times_seconds
                .windows(2)
                .all(|w| w[0] <= w[1])
            && self
                .character_start_times_seconds
                .iter()
                .zip(&self.character_end_times_seconds)
                .all(|(&a, &b)| a.is_finite() && b.is_finite() && a >= 0.0 && b >= a && b <= 360.0)
    }
}
#[derive(Deserialize)]
struct Generated {
    audio_base64: String,
    alignment: Option<Alignment>,
    normalized_alignment: Option<Alignment>,
}
pub struct Speech {
    pub audio: Vec<u8>,
    pub alignment: Option<Alignment>,
    pub normalized_alignment: Option<Alignment>,
    pub character_cost: Option<u64>,
    pub requested_chars: usize,
}
fn safe_label(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}
pub fn valid_voice_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn valid_language(lang: &str) -> bool {
    (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_lowercase())
}
pub fn validate_request(
    text: &str,
    voice_id: &str,
    model_id: &str,
    language: Option<&str>,
) -> Result<usize, String> {
    let chars = text.chars().count();
    if text.trim().is_empty()
        || chars > MAX_CHARS
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
    {
        return Err(format!(
            "Enter 1–{MAX_CHARS} characters of dialogue per voice request"
        ));
    }
    if !valid_voice_id(voice_id) {
        return Err("Invalid voice ID".into());
    }
    if !supported_model(model_id) {
        return Err("Choose a supported ElevenLabs model from the model list".into());
    }
    if language.is_some_and(|l| !valid_language(l)) {
        return Err("Language code must be two or three lowercase letters (e.g. fil, en)".into());
    }
    Ok(chars)
}

// Reuse the existing Ring provider instead of adding AWS-LC for every ABI.
#[allow(deprecated)]
fn agent() -> ureq::Agent {
    agent_with_timeout(Duration::from_secs(90))
}
#[allow(deprecated)]
fn agent_with_timeout(timeout: Duration) -> ureq::Agent {
    let mut tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ));
    // Respect a deployment's explicit standard CA-bundle override (e.g. a
    // managed enterprise proxy). Default remains Mozilla roots. Never disable
    // certificate or hostname verification; this cannot be changed via MCP.
    #[cfg(not(target_os = "android"))]
    if let Some(path) = std::env::var_os("SSL_CERT_FILE") {
        use std::io::Read;
        if let Ok(file) = std::fs::File::open(path) {
            let mut pem = Vec::new();
            if file.take(2 * 1024 * 1024 + 1).read_to_end(&mut pem).is_ok()
                && pem.len() <= 2 * 1024 * 1024
            {
                let certs: Vec<_> = ureq::tls::parse_pem(&pem)
                    .filter_map(|item| match item {
                        Ok(ureq::tls::PemItem::Certificate(cert)) => Some(cert),
                        _ => None,
                    })
                    .collect();
                if !certs.is_empty() {
                    tls = tls.root_certs(ureq::tls::RootCerts::new_with_certs(&certs));
                }
            }
        }
    }
    let tls = tls.build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15).min(timeout)))
        .timeout_global(Some(timeout))
        .build()
        .into()
}
fn network_error(error: ureq::Error) -> String {
    let category = match error {
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::TlsRequired => {
            "TLS verification or connection"
        }
        ureq::Error::HostNotFound => "DNS resolution",
        ureq::Error::Timeout(_) => "timeout",
        ureq::Error::ConnectProxyFailed(_) | ureq::Error::InvalidProxyUrl => "network proxy",
        ureq::Error::Io(_) => "network I/O",
        _ => "HTTPS connection",
    };
    format!("ElevenLabs {category} failed. If generating speech, check quota before retrying.")
}
fn status(code: u16) -> Result<(), String> {
    match code {
        200..=299=>Ok(()),
        401=>Err("ElevenLabs rejected the API key. Check the saved profile.".into()),
        402=>Err("ElevenLabs quota or subscription does not allow this request.".into()),
        403=>Err("ElevenLabs denied this operation. Check key scope and plan.".into()),
        429=>Err("ElevenLabs rate or quota limit reached. Wait for its reset; no other key was used.".into()),
        300..=399=>Err("ElevenLabs returned an unexpected redirect; blocked to protect the key.".into()),
        _=>Err(format!("ElevenLabs request failed with HTTP {code}. Check the voice, model and quota before retrying.")),
    }
}
fn read<T: serde::de::DeserializeOwned>(
    mut response: ureq::http::Response<ureq::Body>,
    limit: u64,
) -> Result<T, String> {
    status(response.status().as_u16())?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_json()
        .map_err(|_| "Invalid or oversized ElevenLabs response".into())
}
fn secret_header(p: &Profile) -> Result<ureq::http::HeaderValue, String> {
    let mut value = ureq::http::HeaderValue::from_str(p.key()).map_err(|_| "Invalid API key")?;
    value.set_sensitive(true);
    Ok(value)
}
fn get<T: serde::de::DeserializeOwned>(
    a: &ureq::Agent,
    p: &Profile,
    path: &str,
) -> Result<T, String> {
    read(
        a.get(&format!("{BASE}{path}"))
            .header("xi-api-key", secret_header(p)?)
            .call()
            .map_err(network_error)?,
        MAX_JSON,
    )
}
fn quota_for(a: &ureq::Agent, p: &Profile) -> Result<Quota, String> {
    get::<Subscription>(a, p, "/v1/user/subscription").map(Into::into)
}
pub fn quota(profile_id: &str, mcp: bool) -> Result<Quota, String> {
    let p = store::profile(profile_id, mcp)?;
    quota_for(&agent(), &p)
}

/// The provider returns a workspace identifier with /v1/user. Ignore all
/// other account identity fields (email, user name, pictures, key preview).
#[derive(Deserialize)]
struct AccountWorkspace {
    workspace_id: String,
    subscription: Subscription,
}

#[derive(Clone, Debug, Serialize)]
pub struct QuotaRow {
    pub profile_id: String,
    pub label: String,
    pub mcp_enabled: bool,
    pub quota: Option<Quota>,
    pub shared_with: Option<String>,
    pub counted_in_total: bool,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct QuotaOverview {
    pub profiles: Vec<QuotaRow>,
    pub verified_workspaces: usize,
    pub total_limit: u64,
    pub total_used: u64,
    pub total_remaining: u64,
    pub unverified_profiles: usize,
    pub inconsistent_workspaces: usize,
    pub note: &'static str,
}
struct Observation {
    info: store::ProfileInfo,
    workspace: Option<String>,
    quota: Result<Quota, String>,
}
fn observe_profile(info: store::ProfileInfo, mcp: bool) -> Observation {
    let p = match store::profile(&info.id, mcp) {
        Ok(profile) => profile,
        Err(e) => {
            return Observation {
                info,
                workspace: None,
                quota: Err(e),
            }
        }
    };
    let a = agent_with_timeout(Duration::from_secs(12));
    match get::<AccountWorkspace>(&a, &p, "/v1/user") {
        Ok(account) if !account.workspace_id.is_empty() && account.workspace_id.len() <= 256 => {
            Observation {
                info,
                workspace: Some(account.workspace_id),
                quota: Ok(account.subscription.into()),
            }
        }
        _ => {
            // Restricted credentials may expose subscription but not identity.
            // Still show the individual balance; never count an unidentified
            // workspace in an allegedly deduplicated total.
            Observation {
                info,
                workspace: None,
                quota: quota_for(&a, &p),
            }
        }
    }
}
fn aggregate(observations: Vec<Observation>) -> QuotaOverview {
    use std::collections::{BTreeMap, BTreeSet};
    let mut groups = BTreeMap::<String, (String, Quota)>::new();
    let mut inconsistent = BTreeSet::<String>::new();
    let mut rows = Vec::new();
    let mut unverified = 0;
    for item in observations {
        let Observation {
            info,
            workspace,
            quota,
        } = item;
        let mut row = QuotaRow {
            profile_id: info.id,
            label: info.label,
            mcp_enabled: info.mcp_enabled,
            quota: None,
            shared_with: None,
            counted_in_total: false,
            error: None,
        };
        match (workspace, quota) {
            (Some(ws), Ok(quota)) => {
                match groups.get_mut(&ws) {
                    Some((first, snapshot)) => {
                        row.shared_with = Some(first.clone());
                        // Two snapshots can race recording. Use the conservative
                        // values in the overview, never sum a duplicate workspace.
                        if snapshot.limit != quota.limit
                            || snapshot.used != quota.used
                            || snapshot.next_reset_unix != quota.next_reset_unix
                        {
                            inconsistent.insert(ws.clone());
                            snapshot.used = snapshot.used.max(quota.used);
                            snapshot.limit = snapshot.limit.min(quota.limit);
                            snapshot.remaining = snapshot.limit.saturating_sub(snapshot.used);
                        }
                    }
                    None => {
                        row.counted_in_total = true;
                        groups.insert(ws, (row.label.clone(), quota.clone()));
                    }
                }
                row.quota = Some(quota);
            }
            (None, Ok(quota)) => {
                row.quota = Some(quota);
                unverified += 1;
                row.error = Some(
                    "Workspace identity unavailable; excluded from the verified total.".into(),
                );
            }
            (_, Err(error)) => {
                unverified += 1;
                row.error = Some(error);
            }
        }
        rows.push(row);
    }
    let (mut limit, mut used, mut remaining) = (0u64, 0u64, 0u64);
    for (_, quota) in groups.values() {
        limit = limit.saturating_add(quota.limit);
        used = used.saturating_add(quota.used);
        remaining = remaining.saturating_add(quota.remaining);
    }
    QuotaOverview{profiles:rows,verified_workspaces:groups.len(),total_limit:limit,total_used:used,total_remaining:remaining,unverified_profiles:unverified,inconsistent_workspaces:inconsistent.len(),
        note:"Sum of distinct verified workspaces, not a pooled credit balance. Consolidated billing may share quota across workspaces. No keys are automatically switched; unavailable identities are excluded."}
}
/// Read-only bounded overview: four concurrent account lookups at most.
pub fn quota_overview(mcp: bool) -> Result<QuotaOverview, String> {
    let profiles = store::list()?
        .into_iter()
        .filter(|p| !mcp || p.mcp_enabled)
        .collect::<Vec<_>>();
    let mut observations = Vec::with_capacity(profiles.len());
    for chunk in profiles.chunks(4) {
        let result = std::thread::scope(|scope| {
            let handles = chunk
                .iter()
                .cloned()
                .map(|info| scope.spawn(move || observe_profile(info, mcp)))
                .collect::<Vec<_>>();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .map_err(|_| "Account quota worker stopped".to_owned())
                })
                .collect::<Result<Vec<_>, String>>()
        })?;
        observations.extend(result);
    }
    Ok(aggregate(observations))
}

pub fn reset_label(timestamp: u64) -> String {
    let Ok(dt) =
        time::OffsetDateTime::from_unix_timestamp(timestamp.try_into().unwrap_or(i64::MAX))
    else {
        return "Reset date unavailable".into();
    };
    let local = time::UtcOffset::local_offset_at(dt).unwrap_or(time::UtcOffset::UTC);
    let at = dt.to_offset(local);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02} UTC{}",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        local
    )
}
pub fn voices(profile_id: &str, mcp: bool, cursor: Option<&str>) -> Result<VoicesPage, String> {
    if cursor.is_some_and(|v| v.len() > 512 || v.chars().any(char::is_control)) {
        return Err("Invalid voice page token".into());
    }
    let p = store::profile(profile_id, mcp)?;
    let a = agent();
    let mut req = a
        .get(&format!("{BASE}/v2/voices"))
        .header("xi-api-key", secret_header(&p)?)
        .query("page_size", "100");
    if let Some(cursor) = cursor {
        req = req.query("next_page_token", cursor);
    }
    let data: Value = read(req.call().map_err(network_error)?, MAX_JSON)?;
    let all = data["voices"]
        .as_array()
        .ok_or("Invalid ElevenLabs voices response")?;
    let voices = all
        .iter()
        .take(100)
        .filter_map(|v| {
            let id = v["voice_id"].as_str()?;
            if !valid_voice_id(id) {
                return None;
            }
            let name = safe_label(v["name"].as_str().unwrap_or("Voice"), 160);
            let label = |k: &str| v["labels"][k].as_str().map(|s| safe_label(s, 40));
            let verified_languages = v["verified_languages"]
                .as_array()
                .into_iter()
                .flatten()
                .take(200)
                .filter_map(|x| x["language"].as_str())
                .filter(|l| valid_language(l))
                .map(str::to_owned)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            Some(Voice {
                id: id.into(),
                name,
                gender: label("gender"),
                age: label("age"),
                language: label("language"),
                verified_languages,
            })
        })
        .collect();
    let next_page_token = data["next_page_token"]
        .as_str()
        .filter(|s| s.len() <= 512 && !s.chars().any(char::is_control))
        .map(str::to_owned);
    Ok(VoicesPage {
        voices,
        next_page_token,
    })
}
pub fn models(profile_id: &str, mcp: bool) -> Result<Vec<Model>, String> {
    let p = store::profile(profile_id, mcp)?;
    let data: Vec<Value> = get(&agent(), &p, "/v1/models")?;
    Ok(data
        .iter()
        .take(100)
        .filter_map(|v| {
            let id = v["model_id"].as_str()?;
            if v["can_do_text_to_speech"] != true || !supported_model(id) {
                return None;
            }
            let languages = v["languages"]
                .as_array()
                .into_iter()
                .flatten()
                .take(150)
                .filter_map(|x| x["language_id"].as_str())
                .filter(|l| valid_language(l))
                .map(str::to_owned)
                .collect();
            Some(Model {
                id: id.into(),
                name: safe_label(v["name"].as_str().unwrap_or(id), 100),
                languages,
            })
        })
        .collect())
}

/// Decode only the documented MP3 payload and bounded alignment arrays.
fn decode_generated(mut d: Generated, chars: usize, cost: Option<u64>) -> Result<Speech, String> {
    if d.audio_base64.len() > MAX_AUDIO.div_ceil(3) * 4 {
        d.audio_base64.clear();
        return Err("Generated audio exceeds the voice memory limit".into());
    }
    let audio = STANDARD
        .decode(d.audio_base64)
        .map_err(|_| "Invalid ElevenLabs audio data")?;
    if audio.is_empty() || audio.len() > MAX_AUDIO {
        return Err("No valid voice audio was returned".into());
    }
    Ok(Speech {
        audio,
        alignment: d.alignment.filter(Alignment::valid),
        normalized_alignment: d.normalized_alignment.filter(Alignment::valid),
        character_cost: cost,
        requested_chars: chars,
    })
}

// Automatic routing is only for explicitly approved, distinct paid workspaces.
// It never cycles free accounts or per-key limits, and never retries a POST.
fn paid_tier(tier: &str) -> bool {
    matches!(
        tier.to_ascii_lowercase().as_str(),
        "starter" | "creator" | "pro" | "scale" | "business" | "enterprise"
    )
}
fn eligible_backup(primary: &str, candidate: &str, q: &Quota, needed: u64) -> bool {
    !primary.is_empty()
        && !candidate.is_empty()
        && primary != candidate
        && paid_tier(&q.tier)
        && q.overage_disabled
        && q.remaining >= needed
}
fn workspace_for(a: &ureq::Agent, p: &Profile) -> Result<AccountWorkspace, String> {
    let account: AccountWorkspace = get(a, p, "/v1/user")?;
    if account.workspace_id.is_empty() || account.workspace_id.len() > 256 {
        return Err("Cannot verify paid workspace identity".into());
    }
    Ok(account)
}

pub fn generate_with_backups(
    profile_id: &str,
    backups: &[String],
    mcp: bool,
    require_standing: bool,
    text: &str,
    voice_id: &str,
    model_id: &str,
    language: Option<&str>,
) -> Result<(Speech, String), String> {
    let chars = validate_request(text, voice_id, model_id, language)?;
    if backups.len() > 4
        || backups
            .iter()
            .any(|id| id.is_empty() || id.len() > 128 || id == profile_id)
    {
        return Err("Provide up to four distinct explicitly authorized backup profile IDs".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    if backups.iter().any(|id| !seen.insert(id)) {
        return Err("Duplicate backup profile ID".into());
    }
    // Hold the single-generation process lock across quota preflight and exactly one POST.
    let _lock = store::generation_lock()?;
    let mut profile = store::profile(profile_id, mcp)?;
    if require_standing && (!mcp || !profile.mcp_always_allow || !backups.is_empty()) {
        return Err("Always allow is not enabled for this key; confirm the voice request locally. Backups require explicit confirmation.".into());
    }
    let a = agent();
    let quota = quota_for(&a, &profile)?;
    if !quota.overage_disabled {
        return Err("Disable usage-based billing in ElevenLabs before generating. ExoMotion uses included credits only.".into());
    }
    let needed = text.len() as u64;
    if quota.remaining < needed {
        let error=format!("Not enough included ElevenLabs credits ({} remain). Wait for reset or choose an authorized account.",quota.remaining);
        // Only exhaustion of the entire verified paid workspace can route to an
        // explicitly allowed, distinct paid workspace. No fallback on free plans,
        // key-level limits, authentication failures, 429s or any generation error.
        if backups.is_empty() || !paid_tier(&quota.tier) {
            return Err(error);
        }
        let primary = workspace_for(&a, &profile)?;
        let primary_quota: Quota = primary.subscription.into();
        if !paid_tier(&primary_quota.tier)
            || !primary_quota.overage_disabled
            || primary_quota.remaining >= needed
        {
            return Err(error);
        }
        let mut chosen = None;
        for id in backups {
            let Ok(candidate) = store::profile(id, mcp) else {
                continue;
            };
            let Ok(ws) = workspace_for(&a, &candidate) else {
                continue;
            };
            let ws_quota: Quota = ws.subscription.into();
            if !eligible_backup(&primary.workspace_id, &ws.workspace_id, &ws_quota, needed) {
                continue;
            }
            let Ok(current) = quota_for(&a, &candidate) else {
                continue;
            };
            if !eligible_backup(&primary.workspace_id, &ws.workspace_id, &current, needed) {
                continue;
            }
            // Never change the requested voice/model. Confirm access using read-only
            // provider endpoints; conservative failure leaves the request unsubmitted.
            let Ok(voice) = get::<Value>(&a, &candidate, &format!("/v1/voices/{voice_id}")) else {
                continue;
            };
            if voice["voice_id"].as_str() != Some(voice_id) {
                continue;
            }
            let Ok(models) = models(id, mcp) else {
                continue;
            };
            if !models.iter().any(|m| {
                m.id == model_id
                    && language.map_or(true, |lang| m.languages.iter().any(|l| l == lang))
            }) {
                continue;
            }
            chosen = Some(candidate);
            break;
        }
        profile=chosen.ok_or_else(||"No explicitly authorized, distinct paid backup workspace has sufficient included credits and access to this voice/model. No generation was sent.".to_owned())?;
    }
    let mut payload = json!({"text":text,"model_id":model_id});
    if let Some(language) = language {
        payload["language_code"] = json!(language);
    }
    let response = a
        .post(&format!(
            "{BASE}/v1/text-to-speech/{voice_id}/with-timestamps?output_format=mp3_44100_128"
        ))
        .header("xi-api-key", secret_header(&profile)?)
        .send_json(payload)
        .map_err(network_error)?;
    let cost = response
        .headers()
        .get("character-cost")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let data: Generated = read(response, MAX_AUDIO_JSON)?;
    Ok((decode_generated(data, chars, cost)?, profile.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_never_uses_free_shared_or_insufficient_profiles() {
        let mut q = Quota {
            tier: "creator".into(),
            used: 0,
            limit: 1000,
            remaining: 1000,
            overage_disabled: true,
            next_reset_unix: None,
            next_reset_local: None,
        };
        assert!(eligible_backup("paid-a", "paid-b", &q, 500));
        assert!(!eligible_backup("paid-a", "paid-a", &q, 500));
        assert!(!eligible_backup("paid-a", "", &q, 500));
        assert!(!eligible_backup("paid-a", "paid-b", &q, 1001));
        q.overage_disabled = false;
        assert!(!eligible_backup("paid-a", "paid-b", &q, 500));
        q.overage_disabled = true;
        q.tier = "free".into();
        assert!(!eligible_backup("paid-a", "paid-b", &q, 500));
        q.tier = "unknown".into();
        assert!(!eligible_backup("paid-a", "paid-b", &q, 500));
    }
    #[test]
    fn overview_counts_workspaces_once_and_excludes_unidentified_accounts() {
        let q = |used, limit| Quota {
            tier: "free".into(),
            used,
            limit,
            remaining: limit - used,
            overage_disabled: true,
            next_reset_unix: Some(1801285536),
            next_reset_local: Some(reset_label(1801285536)),
        };
        let info = |id, label| store::ProfileInfo {
            id: String::from(id),
            label: String::from(label),
            mcp_enabled: true,
            mcp_always_allow: false,
            active: false,
        };
        let result = aggregate(vec![
            Observation {
                info: info("1", "Primary"),
                workspace: Some("workspaceA".into()),
                quota: Ok(q(1000, 10000)),
            },
            Observation {
                info: info("2", "Another key"),
                workspace: Some("workspaceA".into()),
                quota: Ok(q(1200, 10000)),
            },
            Observation {
                info: info("3", "Studio"),
                workspace: Some("workspaceB".into()),
                quota: Ok(q(3000, 30000)),
            },
            Observation {
                info: info("4", "Restricted"),
                workspace: None,
                quota: Ok(q(0, 10000)),
            },
            Observation {
                info: info("5", "Offline"),
                workspace: None,
                quota: Err("Unavailable".into()),
            },
        ]);
        assert_eq!(result.total_limit, 40000);
        assert_eq!(result.total_used, 4200);
        assert_eq!(result.total_remaining, 35800);
        assert_eq!(result.verified_workspaces, 2);
        assert_eq!(result.unverified_profiles, 2);
        assert_eq!(result.inconsistent_workspaces, 1);
        assert_eq!(result.profiles[1].shared_with.as_deref(), Some("Primary"));
        assert!(result.profiles[4].quota.is_none());
        assert_eq!(result.profiles[4].error.as_deref(), Some("Unavailable"));
        // A verified exhausted balance is distinct from a denied quota read.
        let exhausted = aggregate(vec![
            Observation {
                info: info("6", "Exhausted"),
                workspace: Some("workspaceC".into()),
                quota: Ok(q(10000, 10000)),
            },
            Observation {
                info: info("7", "Denied"),
                workspace: None,
                quota: Err("ElevenLabs denied this operation. Check key scope and plan.".into()),
            },
        ]);
        assert_eq!(exhausted.verified_workspaces, 1);
        assert_eq!(exhausted.profiles[0].quota.as_ref().unwrap().remaining, 0);
        assert!(exhausted.profiles[1].quota.is_none());
        assert!(exhausted.profiles[1].error.is_some());
        assert!(!serde_json::to_string(&result)
            .unwrap()
            .contains("workspaceA"));
        assert!(reset_label(1801285536).contains("UTC"));
    }

    #[test]
    fn subscription_overages_fail_closed() {
        let check = |extension: Value, allowed: Option<bool>, entitled: Option<bool>| {
            let sub: Subscription = serde_json::from_value(json!({
                "tier":"starter", "character_count": 300, "character_limit": 10000,
                "max_credit_limit_extension": extension,
                "allowed_to_extend_character_limit": allowed,
                "can_extend_character_limit": entitled
            }))
            .unwrap();
            Quota::from(sub).overage_disabled
        };
        assert!(check(json!(0), Some(true), Some(true)));
        assert!(!check(json!("unlimited"), Some(true), Some(true)));
        assert!(!check(json!(100), Some(false), Some(true)));
        assert!(check(json!(null), Some(false), Some(true)));
        assert!(check(json!(null), None, Some(false)));
        assert!(!check(json!(null), None, None));
    }

    #[test]
    fn bounded_text_and_path_inputs() {
        assert_eq!(
            validate_request(
                "Maligayang bagong taon!",
                "voice123",
                "eleven_v4",
                Some("fil")
            )
            .unwrap(),
            23
        );
        assert!(validate_request("hello", "../bad", "eleven_v4", None).is_err());
        assert!(validate_request("hello", "voice", "arbitrary", None).is_err());
        assert!(validate_request("hello", "voice", "eleven_v4", Some("file://")).is_err());
        assert!(validate_request(&"x".repeat(MAX_CHARS + 1), "voice", "eleven_v4", None).is_err());
        assert!(status(302).is_err() && status(429).is_err());
    }
    #[test]
    #[ignore = "requires an explicitly supplied test key; never generates or stores speech"]
    fn live_readonly_quota() {
        let key = std::env::var("EXOMOTION_ELEVENLABS_LIVE_TEST_KEY")
            .expect("Provide test key privately");
        let p = super::store::test_profile(key);
        let quota =
            quota_for(&agent(), &p).expect("Official ElevenLabs quota request must succeed");
        assert!(quota.limit > 0);
        let account = get::<AccountWorkspace>(&agent(), &p, "/v1/user")
            .expect("Official workspace identity request must succeed");
        assert!(!account.workspace_id.is_empty());
        let snapshot: Quota = account.subscription.into();
        assert!(snapshot.limit > 0);
        println!(
            "Verified ElevenLabs live read-only quota, tier: {}, reset timestamp available: {}",
            quota.tier,
            quota.next_reset_unix.is_some()
        );
    }
    #[test]
    fn parses_bounded_timestamp_result_and_rejects_empty_audio() {
        let d = Generated {
            audio_base64: STANDARD.encode([1u8, 2, 3]),
            alignment: Some(Alignment {
                characters: vec!["H".into(), "i".into()],
                character_start_times_seconds: vec![0., 0.1],
                character_end_times_seconds: vec![0.1, 0.2],
            }),
            normalized_alignment: None,
        };
        let s = decode_generated(d, 2, Some(2)).unwrap();
        assert_eq!(s.audio, [1, 2, 3]);
        assert!(s.alignment.is_some());
        assert_eq!(s.character_cost, Some(2));
        assert!(decode_generated(
            Generated {
                audio_base64: String::new(),
                alignment: None,
                normalized_alignment: None
            },
            1,
            None
        )
        .is_err());
    }
}
