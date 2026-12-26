use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub const MAX_REQUEST: usize = 8_000_000;
/// Bounds serialized JSON, independently of decoded resource budgets.
pub const EXPANDED_MAX_REQUEST: usize = 40_000_000;
pub fn request_limit(mode: crate::limits::ResourceMode) -> usize {
    match mode {
        crate::limits::ResourceMode::Standard => MAX_REQUEST,
        crate::limits::ResourceMode::Expanded => EXPANDED_MAX_REQUEST,
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum NavigationKind {
    Assign,
    Replace,
    Reload,
    PushState,
    ReplaceState,
    TraverseState { delta: i8 },
}
impl NavigationKind {
    pub fn history(self) -> bool {
        matches!(
            self,
            Self::PushState | Self::ReplaceState | Self::TraverseState { .. }
        )
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationRequest {
    pub kind: NavigationKind,
    pub target: String,
    pub base: Option<String>,
    /// Same-origin address at the time of assign/replace, before any later
    /// History writes. This is untrusted resolution input, never the initiator.
    pub document_url: Option<String>,
    /// A form a script sent. The broker applies the same policy as to one the reader sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<ScriptForm>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptForm {
    pub method: String,
    pub fields: Vec<(String, String)>,
}
pub const FORM_FIELDS: usize = 256;
pub const FORM_BYTES: usize = 65_536;
impl NavigationRequest {
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.form.as_ref().is_some_and(|form| {
            self.kind != NavigationKind::Assign
                || !matches!(form.method.as_str(), "GET" | "POST")
                || form.fields.len() > FORM_FIELDS
                || form
                    .fields
                    .iter()
                    .map(|(name, value)| name.len() + value.len())
                    .sum::<usize>()
                    > FORM_BYTES
        }) {
            anyhow::bail!("Invalid script form submission");
        }
        if let Some(address) = &self.document_url {
            if !matches!(self.kind, NavigationKind::Assign | NavigationKind::Replace)
                || LocationParts::new(address)?.href != *address
            {
                anyhow::bail!("Invalid navigation document URL");
            }
        }
        if self.kind.history() {
            // A History request always names a complete destination. It must
            // never be reinterpreted as a Location request or network load.
            if self.base.is_some()
                || LocationParts::new(&self.target)?.href != self.target
                || matches!(self.kind, NavigationKind::TraverseState { delta } if delta == 0 || delta.unsigned_abs() > 31)
            {
                anyhow::bail!("Invalid history request");
            }
        }
        if self.target.len() > 8192
            || self
                .base
                .as_ref()
                .is_some_and(|s| s.len() > 8192 || s.chars().any(char::is_control))
            || self.target.chars().any(char::is_control)
            || (self.kind == NavigationKind::Reload
                && (!self.target.is_empty() || self.base.is_some()))
        {
            anyhow::bail!("Invalid navigation request");
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationParts {
    pub href: String,
    pub origin: String,
    pub protocol: String,
    pub host: String,
    pub hostname: String,
    pub port: String,
    pub pathname: String,
    pub search: String,
    pub hash: String,
}
impl LocationParts {
    pub fn new(address: &str) -> anyhow::Result<Self> {
        if address.len() > 8192 || address.chars().any(char::is_control) {
            anyhow::bail!("Invalid committed document URL");
        }
        let u = url::Url::parse(address)?;
        if u.as_str().len() > 8192
            || !matches!(u.scheme(), "http" | "https")
            || u.host_str().is_none()
            || !u.username().is_empty()
            || u.password().is_some()
        {
            anyhow::bail!("Invalid committed document URL");
        }
        let hostname = u.host().map(|h| h.to_string()).unwrap_or_default();
        let port = u.port().map(|p| p.to_string()).unwrap_or_default();
        Ok(Self {
            href: u.to_string(),
            origin: u.origin().ascii_serialization(),
            protocol: format!("{}:", u.scheme()),
            host: if port.is_empty() {
                hostname.clone()
            } else {
                format!("{hostname}:{port}")
            },
            hostname,
            port,
            pathname: u.path().into(),
            search: u
                .query()
                .filter(|s| !s.is_empty())
                .map(|s| format!("?{s}"))
                .unwrap_or_default(),
            hash: u
                .fragment()
                .filter(|s| !s.is_empty())
                .map(|s| format!("#{s}"))
                .unwrap_or_default(),
        })
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        if serde_json::to_value(Self::new(&self.href)?)? != serde_json::to_value(self)? {
            anyhow::bail!("Inconsistent committed URL parts");
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigationCommit {
    pub kind: NavigationKind,
    pub url: String,
    pub same_document: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationTiming {
    pub time_origin_ms: u64,
    pub response_start_ms: u32,
    pub response_end_ms: u32,
    pub script_start_ms: u32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    pub version: u32,
    pub html: String,
    pub width: usize,
    #[serde(default = "default_document_rows")]
    pub rows: usize,
    pub javascript: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reader: bool,
    /// The terminal can draw pictures: reserve room for them instead of printing alt text alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pictures: bool,
    /// Linked stylesheets only. A URL can also name a script, whose
    /// response must independently pass its own MIME and policy checks.
    pub resources: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub script_sources: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "StyleImports::is_empty")]
    pub style_imports: StyleImports,
    pub base_url: String,
    pub csp: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub navigation_timing: Option<NavigationTiming>,
    /// What this origin stored earlier. Empty when the document runs no script.
    #[serde(default, skip_serializing_if = "StoredData::is_empty")]
    pub storage: StoredData,
    #[serde(default)]
    pub limits: crate::limits::Limits,
    /// Lay the page out as a tree of boxes (`METIS_LAYOUT=new`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_layout: bool,
}
/// Text one origin may keep in one storage area: names and values, in UTF-8 bytes. A script
/// can hold more while its document lives, but only this much is saved.
pub const STORAGE_BYTES: usize = 262_144;
pub const STORAGE_KEYS: usize = 1024;
/// Cookies a script may set between two replies, and the length of one.
pub const COOKIE_WRITES: usize = 128;
pub const COOKIE_BYTES: usize = 4096;

/// `localStorage` and `sessionStorage` as a document finds them.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredData {
    #[serde(default)]
    pub databases: String,
    /// `document.cookie` as the broker allows it: never an HttpOnly cookie.
    #[serde(default)]
    pub cookies: String,
    pub local: BTreeMap<String, String>,
    pub session: BTreeMap<String, String>,
}
impl StoredData {
    pub fn is_empty(&self) -> bool {
        self.databases.is_empty()
            && self.cookies.is_empty()
            && self.local.is_empty()
            && self.session.is_empty()
    }
    fn valid(&self) -> bool {
        self.databases.len() <= STORAGE_BYTES
            && self.cookies.len() <= STORAGE_BYTES
            && storable(&self.local)
            && storable(&self.session)
    }
}
/// Whether one area is within what the broker keeps.
pub fn storable(area: &BTreeMap<String, String>) -> bool {
    let size: usize = area
        .iter()
        .map(|(name, value)| name.len() + value.len())
        .sum();
    area.len() <= STORAGE_KEYS && size <= STORAGE_BYTES
}

/// What a script changed in one area since the last reply. Only the difference is sent, so
/// two tabs of one site do not undo each other's writes.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageChange {
    /// Everything was removed before `entries` were written.
    pub cleared: bool,
    /// `None` removes the name.
    pub entries: BTreeMap<String, Option<String>>,
}
impl StorageChange {
    pub fn is_empty(&self) -> bool {
        !self.cleared && self.entries.is_empty()
    }
    /// Apply the change, or leave the area alone and return false when it would not fit.
    pub fn apply(&self, area: &mut BTreeMap<String, String>) -> bool {
        let mut next = if self.cleared {
            BTreeMap::new()
        } else {
            area.clone()
        };
        for (name, value) in &self.entries {
            match value {
                Some(value) => next.insert(name.clone(), value.clone()),
                None => next.remove(name),
            };
        }
        let fits = storable(&next);
        if fits {
            *area = next;
        }
        fits
    }
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageChanges {
    #[serde(default)]
    pub databases: Option<String>,
    /// Assignments to `document.cookie`, in order. Untrusted: the broker applies the
    /// same rules as to a response header, and more.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cookies: Vec<String>,
    pub local: StorageChange,
    pub session: StorageChange,
}
impl StorageChanges {
    pub fn is_empty(&self) -> bool {
        self.databases.is_none()
            && self.cookies.is_empty()
            && self.local.is_empty()
            && self.session.is_empty()
    }
}

pub const MAX_STYLE_IMPORTS: usize = 32;
pub const MAX_IMPORT_DEPTH: usize = 4;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleImports {
    /// Document href to resolved external stylesheet URL.
    pub roots: BTreeMap<String, String>,
    /// Imported CSS only. Never exposed as a script or module source.
    pub bodies: BTreeMap<String, String>,
}
impl StyleImports {
    fn is_empty(&self) -> bool {
        self.roots.is_empty() && self.bodies.is_empty()
    }
}

pub fn valid_import_target(target: &str) -> bool {
    !target.is_empty() && target.len() <= 8192 && !target.chars().any(char::is_control)
}

fn default_document_rows() -> usize {
    24
}

impl RenderRequest {
    pub fn resource_size(&self) -> usize {
        self.resources
            .values()
            .chain(self.script_sources.values())
            .chain(self.style_imports.bodies.values())
            .map(String::len)
            .sum()
    }
    pub fn validate_for_mode(&self, mode: crate::limits::ResourceMode) -> anyhow::Result<()> {
        if self.limits.mode != mode {
            anyhow::bail!("Renderer resource mode differs from trusted worker mode");
        }
        self.validate()
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        self.limits.validate()?;
        if self.navigation_timing.is_some_and(|timing| {
            timing.time_origin_ms == 0
                || timing.time_origin_ms > (1u64 << 53) - 120_001
                || timing.response_start_ms > timing.response_end_ms
                || timing.response_end_ms > timing.script_start_ms
                || timing.script_start_ms > 120_000
        }) {
            anyhow::bail!("Invalid navigation timing");
        }
        if self.csp.len() > 32
            || self
                .csp
                .iter()
                .any(|s| s.len() > 8192 || s.chars().any(char::is_control))
            || self.base_url.len() > 8192
            || url::Url::parse(&self.base_url).map_or(true, |url| {
                !matches!(url.scheme(), "http" | "https") || url.host_str().is_none()
            })
            || self.base_url.chars().any(char::is_control)
            || LocationParts::new(&self.base_url).is_err()
        {
            anyhow::bail!("Invalid renderer document policy");
        }
        if self.version != 1
            || self.html.len() > self.limits.page_bytes
            || self.resources.len() + self.script_sources.len() > self.limits.resource_count
            || self
                .resources
                .iter()
                .chain(&self.script_sources)
                .any(|(key, value)| key.len() > 8192 || value.len() > self.limits.resource_bytes)
            || self.style_imports.roots.len() > self.resources.len()
            || self.style_imports.bodies.len() > MAX_STYLE_IMPORTS
            || self
                .style_imports
                .roots
                .iter()
                .any(|(name, url)| !self.resources.contains_key(name) || !valid_import_target(url))
            || self
                .style_imports
                .bodies
                .keys()
                .any(|url| !valid_import_target(url))
            || self.resource_size() > self.limits.resource_bytes
            || !self.storage.valid()
        {
            anyhow::bail!("Renderer request exceeds protocol limits");
        }
        Ok(())
    }
}

pub const SCRIPT_HTTP_BODY_LIMIT: usize = 65536;
pub const SCRIPT_HTTP_RESPONSE_LIMIT: usize = 1_048_576;
pub fn script_response_limit(mode: crate::limits::ResourceMode) -> usize {
    match mode {
        crate::limits::ResourceMode::Standard => SCRIPT_HTTP_RESPONSE_LIMIT,
        crate::limits::ResourceMode::Expanded => 4 * SCRIPT_HTTP_RESPONSE_LIMIT,
    }
}
/// A dynamically inserted `<script src>` may be a large application chunk
/// (YouTube's is over 10 MiB); it is still bounded by the document's script
/// budget, and fetch/XHR bodies keep the smaller limit.
pub const SCRIPT_LOAD_LIMIT: usize = 16 * 1_048_576;
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptLoad {
    pub nonce: Option<String>,
    pub integrity: Option<String>,
    #[serde(default)]
    pub allow_embedding: bool,
    /// An ES module (or one of its imports). Module loads use their own request ids and
    /// per-document cap, so a module graph cannot starve XHR and fetch, or the reverse.
    #[serde(default)]
    pub module: bool,
    /// Imported by a script that was written in the page, rather than asked for by a running one.
    #[serde(default)]
    pub parser_inserted: bool,
}
/// Request ids 1..=SCRIPT_HTTP_IDS belong to XHR, fetch, dynamic scripts and media probes.
pub const SCRIPT_HTTP_IDS: u32 = 64;
/// Requests one worker reply may carry. More wait for the next one.
pub const SCRIPT_HTTP_BATCH: usize = 16;
/// Ids above that, up to this value, belong to module loads.
pub const MODULE_HTTP_LAST_ID: u32 = SCRIPT_HTTP_IDS + MODULE_LOADS_PER_DOCUMENT as u32;
pub const MODULE_LOADS_PER_DOCUMENT: usize = 128;
/// The warning of a page that asked for more modules than that.
pub const TOO_MANY_MODULES: &str = "Module limit reached: the page's later modules were not loaded";
/// The warning of a document that names more script and style files than its mode loads.
pub const FILES_LEFT_OUT: &str = "Not all of the page's script and style files are loaded";
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptHttpRequest {
    pub id: u32,
    pub method: String,
    pub target: String,
    pub base: Option<String>,
    /// Same-origin fallback for resolving a captured base candidate.
    pub document_url: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    /// Binary request representation on the wire. Independent of response type.
    #[serde(default)]
    pub body_is_base64: bool,
    pub timeout_ms: u32,
    pub interactive: bool,
    #[serde(default)]
    pub binary: bool,
    #[serde(default)]
    pub allow_cors: bool,
    #[serde(default)]
    pub omit_credentials: bool,
    /// The page asked for credentials. They are never sent to another origin,
    /// but that origin must still answer as for a credentialed request.
    #[serde(default)]
    pub include_credentials: bool,
    #[serde(default)]
    pub script: Option<ScriptLoad>,
    /// A `<link rel=stylesheet>` a script added, loaded as one written in the page is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stylesheet: Option<StylesheetLoad>,
    #[serde(default)]
    pub media_probe: bool,
    /// `mode: 'no-cors'`: sent as a form or picture would be, and never read by the page.
    #[serde(default)]
    pub no_cors: bool,
    #[serde(default)]
    pub redirect: Redirects,
}
/// What a page wants done when the answer sends its request elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Redirects {
    #[default]
    Follow,
    Error,
    Manual,
}
/// Headers that belong to the browser. The Fetch standard's list, with the ones that change
/// the method or the browser's name.
fn reserved_header(name: &str) -> bool {
    matches!(
        name,
        "accept-charset"
            | "accept-encoding"
            | "access-control-request-headers"
            | "access-control-request-method"
            | "access-control-request-private-network"
            | "connection"
            | "content-length"
            | "cookie"
            | "cookie2"
            | "date"
            | "dnt"
            | "expect"
            | "host"
            | "keep-alive"
            | "origin"
            | "referer"
            | "set-cookie"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "user-agent"
            | "via"
            | "x-http-method"
            | "x-http-method-override"
            | "x-method-override"
    ) || name.starts_with("proxy-")
        || name.starts_with("sec-")
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StylesheetLoad {
    pub nonce: Option<String>,
    pub integrity: Option<String>,
}
// Data URLs are decoded inside the broker. A larger local payload does not
// expand the address budget for network requests, scripts or document bases.
fn script_http_url_valid(value: &str, allow_data: bool) -> bool {
    let limit = if allow_data
        && value
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    {
        65_536
    } else {
        8192
    };
    value.len() <= limit && !value.chars().any(char::is_control)
}

impl ScriptHttpRequest {
    pub fn changes_state(&self) -> bool {
        matches!(self.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE")
    }

    fn body_bytes(&self) -> anyhow::Result<Option<Vec<u8>>> {
        use base64::Engine as _;
        let Some(body) = &self.body else {
            anyhow::ensure!(!self.body_is_base64, "Missing binary body");
            return Ok(None);
        };
        anyhow::ensure!(self.changes_state(), "Unexpected request body");
        let bytes = if self.body_is_base64 {
            anyhow::ensure!(
                body.len() <= SCRIPT_HTTP_BODY_LIMIT.div_ceil(3) * 4,
                "Encoded body too large"
            );
            base64::engine::general_purpose::STANDARD.decode(body)?
        } else {
            anyhow::ensure!(body.len() <= SCRIPT_HTTP_BODY_LIMIT, "Text body too large");
            body.as_bytes().to_vec()
        };
        anyhow::ensure!(
            bytes.len() <= SCRIPT_HTTP_BODY_LIMIT,
            "Request body too large"
        );
        Ok(Some(bytes))
    }
    /// Module loads must use the module id range and every other request the original one.
    pub fn id_valid(&self) -> bool {
        if self.script.as_ref().is_some_and(|script| script.module) {
            (SCRIPT_HTTP_IDS + 1..=MODULE_HTTP_LAST_ID).contains(&self.id)
        } else {
            (1..=SCRIPT_HTTP_IDS).contains(&self.id)
        }
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        self.validate_and_decode_body().map(drop)
    }
    pub fn validate_and_decode_body(&self) -> anyhow::Result<Option<Vec<u8>>> {
        if let Some(address) = &self.document_url {
            if self.base.is_none() || LocationParts::new(address)?.href != *address {
                anyhow::bail!("Invalid HTTP document URL");
            }
        }
        let module = self.script.as_ref().is_some_and(|script| script.module);
        if !self.id_valid()
            || (module && (self.method != "GET" || self.body.is_some() || !self.allow_cors))
            || !matches!(self.method.as_str(), "GET" | "HEAD") && !self.changes_state()
            || !script_http_url_valid(&self.target, self.method == "GET" && self.script.is_none())
            || (self.media_probe
                && (self.method != "HEAD"
                    || self.script.is_some()
                    || self.binary
                    || !self.omit_credentials
                    || !self.headers.is_empty()))
            || self.stylesheet.as_ref().is_some_and(|sheet| {
                self.method != "GET"
                    || self.binary
                    || self.media_probe
                    || self.script.is_some()
                    || !self.headers.is_empty()
                    || [&sheet.nonce, &sheet.integrity]
                        .iter()
                        .any(|value| value.as_ref().is_some_and(|value| value.len() > 4096))
            })
            || self.script.as_ref().is_some_and(|script| {
                self.method != "GET"
                    || self.binary
                    || !self.headers.is_empty()
                    || script
                        .nonce
                        .as_ref()
                        .is_some_and(|value| value.len() > 4096)
                    || script
                        .integrity
                        .as_ref()
                        .is_some_and(|value| value.len() > 4096)
            })
            || (self.no_cors
                && (!matches!(self.method.as_str(), "GET" | "HEAD" | "POST")
                    || self.allow_cors
                    || self.script.is_some()
                    || self.stylesheet.is_some()
                    || self.media_probe))
            || self
                .base
                .as_deref()
                .is_some_and(|base| !script_http_url_valid(base, false))
            || self.headers.len() > 16
            || self.headers.iter().any(|(name, value)| {
                let allowed = match name.as_str() {
                    "content-encoding" => {
                        self.changes_state()
                            && self.body_is_base64
                            && value.eq_ignore_ascii_case("gzip")
                    }
                    "range" => self.method == "GET" && valid_byte_range(value),
                    name => !reserved_header(name),
                };
                !allowed
                    || name.len() > 64
                    || value.len() > 2048
                    || !name.bytes().all(|byte| {
                        byte.is_ascii_lowercase()
                            || byte.is_ascii_digit()
                            || b"!#$%&'*+.^_`|~-".contains(&byte)
                    })
                    || !value
                        .bytes()
                        .all(|byte| byte == b'\t' || (32..=126).contains(&byte))
            })
        {
            anyhow::bail!("Invalid script HTTP request");
        }
        self.body_bytes()
    }
}
fn valid_byte_range(value: &str) -> bool {
    fn offset(value: &str) -> Option<u64> {
        if value.is_empty() || value.len() > 20 || !value.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        value.parse().ok()
    }
    let Some((first, last)) = value.strip_prefix("bytes=").and_then(|v| v.split_once('-')) else {
        return false;
    };
    offset(first)
        .is_some_and(|first| last.is_empty() || offset(last).is_some_and(|last| last >= first))
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptHttpResult {
    pub id: u32,
    pub status: u16,
    pub status_text: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub text: String,
    pub timed_out: bool,
    #[serde(default)]
    pub redirected: bool,
    #[serde(default)]
    pub cors: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted_script_errors: bool,
    /// Answered, but nothing about the answer may reach the page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opaque: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_base64: Option<String>,
}
impl ScriptHttpResult {
    pub fn validate(&self) -> anyhow::Result<()> {
        self.validate_for_mode(crate::limits::ResourceMode::Standard)
    }
    pub fn validate_for_mode(&self, mode: crate::limits::ResourceMode) -> anyhow::Result<()> {
        let limit = script_response_limit(mode);
        if !(1..=MODULE_HTTP_LAST_ID).contains(&self.id)
            || (self.status != 0 && !(100..=599).contains(&self.status))
            || self.status_text.len() > 128
            || !script_http_url_valid(&self.url, true)
            || self.headers.len() > 32
            || self.headers.iter().any(|(name, value)| {
                name.len() > 64
                    || value.len() > 2048
                    || matches!(name.as_str(), "set-cookie" | "set-cookie2")
            })
            || self.text.len() > SCRIPT_LOAD_LIMIT
            || self.bytes_base64.as_ref().is_some_and(|bytes| {
                let unpadded = bytes.trim_end_matches('=');
                let padding = bytes.len() - unpadded.len();
                self.status == 0
                    || !self.text.is_empty()
                    || bytes.len() > limit.div_ceil(3) * 4
                    || bytes.len() % 4 != 0
                    || padding > 2
                    || bytes.len() / 4 * 3 - padding > limit
                    || !unpadded
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'))
            })
        {
            anyhow::bail!("Invalid script HTTP response");
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
/// The broker can borrow cached render requests and CSS during serialization.
/// Deserialization always uses the owned defaults in the worker.
pub enum Command<R = Box<RenderRequest>, S = String> {
    /// Compile the built-in libraries now, before the document is known. The reply carries
    /// no page. A worker that already has a document refuses it.
    Prepare {
        limits: crate::limits::Limits,
    },
    ScanStylesheet {
        css: S,
    },
    CompleteScriptHttp {
        result: ScriptHttpResult,
        width: usize,
    },
    Sockets {
        events: Vec<SocketEvent>,
        width: usize,
    },
    /// Pause the document clock between tab activations. No script is run.
    SetSuspended {
        suspended: bool,
    },
    /// What `document.cookie` reads from now on.
    SetCookies {
        cookies: String,
    },
    /// Move the paused document into the worker's bounded list of suspended documents.
    Park,
    /// Resume the spare document and optionally pause the current one in its place.
    RestoreParked {
        #[serde(default)]
        slot: usize,
        keep_current: bool,
        #[serde(default)]
        databases: String,
        source: Option<String>,
        #[serde(default)]
        cleared: bool,
        local: BTreeMap<String, String>,
    },
    ForgetParked {
        slot: usize,
    },
    /// Reads what a document asks for before it is laid out. No active document is installed.
    Discover {
        request: R,
    },
    CommitLocation {
        kind: NavigationKind,
        parts: Box<LocationParts>,
        width: usize,
    },
    Image {
        request: crate::media::ImageRequest,
    },
    /// Natural sizes of pictures by their `src`, zero for the ones that cannot be shown.
    Pictures {
        sizes: Vec<(String, u32, u32)>,
        width: usize,
    },
    Render {
        request: R,
    },
    Event {
        target: usize,
        kind: String,
        value: Option<String>,
        width: usize,
    },
    Edit {
        target: usize,
        kind: String,
        value: String,
        width: usize,
    },
    Fields {
        fields: Vec<FieldUpdate>,
        submit: Option<usize>,
        /// The button that submits, for the event the page sees.
        #[serde(default)]
        submitter: Option<usize>,
        width: usize,
    },
    Tick {
        width: usize,
        /// The first row of the page on the screen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        row: Option<usize>,
    },
    Reader {
        width: usize,
        enabled: bool,
    },
    Resize {
        width: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<usize>,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldUpdate {
    pub target: usize,
    pub value: String,
    pub checked: Option<bool>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope<R = Box<RenderRequest>, S = String> {
    pub id: u64,
    pub payload: Command<R, S>,
}
/// Largest WebSocket message a page may receive and send.
pub const SOCKET_MESSAGE_IN: usize = 1_048_576;
pub const SOCKET_MESSAGE_OUT: usize = 262_144;
pub const SOCKET_IDS: u32 = 1024;
pub const SOCKET_ACTIONS: usize = 64;
/// What a page asks of its WebSockets. Untrusted: the broker decides about each address.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum SocketAction {
    Open {
        id: u32,
        url: String,
        protocols: Vec<String>,
    },
    Text {
        id: u32,
        data: String,
    },
    /// Base64.
    Binary {
        id: u32,
        data: String,
    },
    Close {
        id: u32,
        code: Option<u16>,
        reason: String,
    },
}
impl SocketAction {
    pub fn id(&self) -> u32 {
        match self {
            Self::Open { id, .. }
            | Self::Text { id, .. }
            | Self::Binary { id, .. }
            | Self::Close { id, .. } => *id,
        }
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        let token = |name: &String| {
            (1..=256).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+.^_`|~-".contains(&b))
        };
        let valid = (1..=SOCKET_IDS).contains(&self.id())
            && match self {
                Self::Open { url, protocols, .. } => {
                    url.len() <= 8192 && protocols.len() <= 32 && protocols.iter().all(token)
                }
                Self::Text { data, .. } => data.len() <= SOCKET_MESSAGE_OUT,
                Self::Binary { data, .. } => data.len() <= SOCKET_MESSAGE_OUT.div_ceil(3) * 4,
                Self::Close { code, reason, .. } => {
                    reason.len() <= 123
                        && code.is_none_or(|code| code == 1000 || (3000..5000).contains(&code))
                }
            };
        if !valid {
            anyhow::bail!("Invalid WebSocket action");
        }
        Ok(())
    }
}
/// What the broker reports about a page's WebSockets.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase", deny_unknown_fields)]
pub enum SocketEvent {
    Open {
        id: u32,
        protocol: String,
    },
    Text {
        id: u32,
        data: String,
    },
    /// Base64.
    Binary {
        id: u32,
        data: String,
    },
    Close {
        id: u32,
        code: u16,
        reason: String,
        clean: bool,
        /// Why it failed, for the page diagnostics; the page itself is not told.
        note: String,
    },
    /// Every connection ended while the document was paused.
    Lost,
}
impl SocketEvent {
    pub fn size(&self) -> usize {
        match self {
            Self::Text { data, .. } | Self::Binary { data, .. } => data.len(),
            _ => 0,
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sockets: Vec<SocketAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub import_targets: Vec<String>,
    pub id: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script_http: Vec<ScriptHttpRequest>,
    #[serde(default)]
    pub navigation: Option<NavigationRequest>,
    #[serde(default)]
    pub commits: Vec<NavigationCommit>,
    /// Untrusted: the broker files it under the origin of the document it loaded.
    #[serde(default, skip_serializing_if = "StorageChanges::is_empty")]
    pub storage: StorageChanges,
    pub page: Option<crate::engine::Page>,
    #[serde(default)]
    pub frame: Option<crate::media::Frame>,
    pub prevented: bool,
    pub error: Option<String>,
}
/// Serializing must also stop at the wire budget: decoded strings can expand
/// sixfold under JSON escaping. No partial frame is sent on serialization failure.
pub fn encode_request<R: Serialize, S: Serialize>(
    envelope: &Envelope<R, S>,
    mode: crate::limits::ResourceMode,
) -> anyhow::Result<Vec<u8>> {
    encode_frame(envelope, request_limit(mode))
}

/// Bound serialization before writing a single IPC frame, including its delimiter.
pub fn encode_frame(value: &impl Serialize, limit: usize) -> anyhow::Result<Vec<u8>> {
    let mut writer = FrameWriter {
        bytes: Vec::new(),
        limit: limit.saturating_sub(1),
    };
    serde_json::to_writer(&mut writer, value)?;
    writer.bytes.push(b'\n');
    Ok(writer.bytes)
}
struct FrameWriter {
    bytes: Vec<u8>,
    limit: usize,
}
impl std::io::Write for FrameWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let length = self
            .bytes
            .len()
            .checked_add(data.len())
            .filter(|length| *length <= self.limit)
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Renderer request exceeds serialized frame limit",
                )
            })?;
        if length > self.bytes.capacity() {
            let capacity = self
                .bytes
                .capacity()
                .max(4096)
                .saturating_mul(2)
                .max(length)
                .min(self.limit);
            self.bytes.reserve_exact(capacity - self.bytes.len());
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
/// Every frame is bounded before JSON parsing, including a missing delimiter.
pub fn frame(reader: &mut impl std::io::BufRead, max: usize) -> anyhow::Result<Option<Vec<u8>>> {
    use std::io::{BufRead, Read};
    let mut data = Vec::new();
    (&mut *reader)
        .take((max + 1) as u64)
        .read_until(b'\n', &mut data)?;
    if data.is_empty() {
        return Ok(None);
    }
    if data.len() > max || data.last() != Some(&b'\n') {
        anyhow::bail!("Invalid or oversized IPC frame");
    }
    data.pop();
    Ok(Some(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_serialization_bounds_escaping_before_allocating_the_complete_frame() {
        use std::io::Write;
        let mut writer = FrameWriter {
            bytes: Vec::new(),
            limit: 16,
        };
        writer.write_all(b"12345678").unwrap();
        assert!(writer.write_all(b"123456789").is_err());
        assert_eq!(writer.bytes, b"12345678");
        assert!(writer.bytes.capacity() <= 16);
        let envelope: Envelope = Envelope {
            id: 7,
            payload: Command::Resize {
                width: 80,
                rows: None,
            },
        };
        let mut expected = serde_json::to_vec(&envelope).unwrap();
        expected.push(b'\n');
        assert_eq!(
            encode_request(&envelope, crate::limits::ResourceMode::Standard).unwrap(),
            expected
        );
    }
    #[test]
    fn trusted_mode_controls_resource_validation_and_serialized_frame_budget() {
        use crate::limits::{Limits, ResourceMode};
        let mut request = RenderRequest {
            version: 1,
            html: "<p>page</p>".into(),
            width: 80,
            rows: 24,
            javascript: false,
            reader: false,
            pictures: false,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: BTreeMap::from([("/large.js".into(), "x".repeat(3_000_000))]),
            base_url: "https://example.com/".into(),
            csp: vec![],
            navigation_timing: None,
            storage: Default::default(),
            limits: Limits::default(),
            new_layout: false,
        };
        assert!(request.validate().is_err());
        request.limits = Limits::expanded();
        request.validate_for_mode(ResourceMode::Expanded).unwrap();
        assert!(request.validate_for_mode(ResourceMode::Standard).is_err());
        request
            .resources
            .insert("/large.js".into(), "\0".repeat(7_000_000));
        request.validate().unwrap();
        let envelope: Envelope = Envelope {
            id: 1,
            payload: Command::Render {
                request: Box::new(request),
            },
        };
        assert!(encode_request(&envelope, ResourceMode::Expanded).is_err());
        let mut encoded = serde_json::to_vec(&envelope).unwrap();
        encoded.push(b'\n');
        assert!(encoded.len() > request_limit(ResourceMode::Expanded));
        assert!(frame(
            &mut std::io::Cursor::new(&encoded),
            request_limit(ResourceMode::Expanded)
        )
        .is_err());
        assert_eq!(request_limit(ResourceMode::Standard), 8_000_000);
        assert_eq!(crate::engine::MAX_OUTPUT, 8_000_000);
    }
    #[test]
    fn oversized_frames_stop_reading_at_the_bound() {
        let mut input = std::io::Cursor::new(vec![b'x'; 100]);
        assert!(frame(&mut input, 16).is_err());
        assert_eq!(input.position(), 17);
        assert!(frame(&mut std::io::Cursor::new(b"unterminated"), 100).is_err());
    }
    #[test]
    fn location_metadata_is_canonical_consistent_and_byte_bounded() {
        let mut parts = LocationParts::new("https://example.com:443/path?x=1#part").unwrap();
        assert_eq!(parts.href, "https://example.com/path?x=1#part");
        assert_eq!(parts.host, "example.com");
        parts.validate().unwrap();
        parts.origin = "https://forged.invalid".into();
        assert!(parts.validate().is_err());
        assert!(LocationParts::new(&format!("https://example.com/{}", "界".repeat(1000))).is_err());
        assert!(LocationParts::new("https://user:password@example.com/").is_err());
        let ipv6 = LocationParts::new("http://[::1]:8080/path").unwrap();
        assert_eq!(ipv6.host, "[::1]:8080");
        ipv6.validate().unwrap();
    }
    #[test]
    fn a_large_script_fits_the_total_budget_and_tightened_limits_are_enforced() {
        let mut request = RenderRequest {
            version: 1,
            html: "<p>page</p>".into(),
            width: 80,
            rows: 24,
            javascript: true,
            reader: false,
            pictures: false,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: BTreeMap::from([("/large.js".into(), "x".repeat(1_210_000))]),
            base_url: "https://example.com/".into(),
            csp: vec![],
            navigation_timing: None,
            storage: Default::default(),
            limits: Default::default(),
            new_layout: false,
        };
        request.validate().unwrap();
        request
            .resources
            .insert("/second.js".into(), "x".repeat(800_000));
        assert!(request.validate().is_err());
        request.resources.remove("/second.js");
        request
            .script_sources
            .insert("/large.js".into(), "x".repeat(800_000));
        assert_eq!(request.resource_size(), 2_010_000);
        assert!(
            request.validate().is_err(),
            "CSS and script share the byte budget"
        );
        request
            .script_sources
            .insert("/large.js".into(), "tiny".into());
        request.limits.resource_count = 1;
        assert!(
            request.validate().is_err(),
            "CSS and script at the same URL count twice"
        );
        request.script_sources.clear();
        request.limits.resource_bytes = 1_000_000;
        assert!(request.validate().is_err());
        request.resources.clear();
        request.limits.resource_count = 0;
        request.resources.insert("/tiny.js".into(), "x".into());
        assert!(request.validate().is_err());
        request.resources.clear();
        request.limits.page_bytes = 16_384;
        request.html = "x".repeat(16_385);
        assert!(request.validate().is_err());
    }
    #[test]
    fn committed_location_parts_are_canonical_and_reject_forged_metadata() {
        for address in [
            "https://example.com:8443/a?b=1#start",
            "http://[::1]:8080/#",
            "https://example.com/?#",
        ] {
            let mut parts = LocationParts::new(address).unwrap();
            parts.validate().unwrap();
            parts.hostname = "forged.invalid".into();
            assert!(parts.validate().is_err());
        }
        for address in [
            "https://user:secret@example.com/",
            "file:///etc/passwd",
            "https://example.com/\n",
        ] {
            assert!(LocationParts::new(address).is_err());
        }
    }
    #[test]
    fn script_http_accepts_only_single_forward_byte_ranges_on_get() {
        for valid in ["bytes=0-", "bytes=1-3", "bytes=18446744073709551615-"] {
            assert!(valid_byte_range(valid), "{valid}");
        }
        for invalid in [
            "bytes=-3",
            "bytes=2-1",
            "bytes=1-2,4-5",
            "bytes=+1-2",
            "bytes=18446744073709551616-",
        ] {
            assert!(!valid_byte_range(invalid), "{invalid}");
        }
        let mut request: ScriptHttpRequest = serde_json::from_value(serde_json::json!({
            "id": 1, "method": "GET", "target": "/segment", "base": null,
            "headers": {"range": "bytes=0-9"}, "body": null, "timeout_ms": 0,
            "interactive": false
        }))
        .unwrap();
        assert!(request.validate().is_ok());
        request.method = "POST".into();
        assert!(request.validate().is_err());
    }

    #[test]
    fn script_http_binary_response_requires_bounded_base64() {
        let mut response = ScriptHttpResult {
            id: 1,
            status: 200,
            bytes_base64: Some("AP+AwEE=".into()),
            ..Default::default()
        };
        assert!(response.validate().is_ok());
        response.text = "ambiguous".into();
        assert!(response.validate().is_err());
        response.text.clear();
        for invalid in ["A===", "AAAA====", "A=A=", "A"] {
            response.bytes_base64 = Some(invalid.into());
            assert!(response.validate().is_err());
        }
        response.bytes_base64 = Some("A".repeat(SCRIPT_HTTP_RESPONSE_LIMIT.div_ceil(3) * 4));
        assert!(response.validate().is_err());
        let expanded = crate::limits::ResourceMode::Expanded;
        assert!(response.validate_for_mode(expanded).is_ok());
        response.bytes_base64 = Some("A".repeat(script_response_limit(expanded).div_ceil(3) * 4));
        assert!(response.validate_for_mode(expanded).is_err());
    }

    #[test]
    fn script_responses_may_exceed_the_fetch_limit_up_to_the_script_load_limit() {
        let mut response = ScriptHttpResult {
            id: 1,
            status: 200,
            url: "https://example.test/chunk.js".into(),
            text: "x".repeat(SCRIPT_HTTP_RESPONSE_LIMIT + 1),
            ..Default::default()
        };
        assert!(response.validate().is_ok());
        response.text = "x".repeat(SCRIPT_LOAD_LIMIT);
        assert!(response.validate().is_ok());
        response.text.push('x');
        assert!(response.validate().is_err());
    }

    #[test]
    fn script_posts_validate_binary_data_before_network_admission() {
        use base64::Engine as _;
        let mut request: ScriptHttpRequest = serde_json::from_value(serde_json::json!({
            "id":1, "method":"POST", "target":"/save", "headers":{},
            "timeout_ms":0, "interactive":false, "body_is_base64":true
        }))
        .unwrap();
        assert!(request.validate().is_err());
        for invalid in ["*", "QQ", "QR=="] {
            request.body = Some(invalid.into());
            assert!(request.validate().is_err());
        }
        let bytes = vec![255; SCRIPT_HTTP_BODY_LIMIT];
        let encode = base64::engine::general_purpose::STANDARD;
        request.body = Some(encode.encode(&bytes));
        request
            .headers
            .insert("content-encoding".into(), "gzip, gzip".into());
        assert!(request.validate().is_err());
        request
            .headers
            .insert("content-encoding".into(), "gzip".into());
        assert_eq!(request.validate_and_decode_body().unwrap(), Some(bytes));
        request.method = "GET".into();
        assert!(request.validate().is_err());
        request.method = "POST".into();
        request.body = Some(encode.encode(vec![0; SCRIPT_HTTP_BODY_LIMIT + 1]));
        assert!(request.validate().is_err());
    }

    #[test]
    fn script_http_limits_reject_forbidden_headers_and_excessive_bodies() {
        let mut request = ScriptHttpRequest {
            id: 1,
            method: "POST".into(),
            target: "/endpoint".into(),
            base: None,
            document_url: None,
            headers: BTreeMap::from([("x-fixture".into(), "ok".into())]),
            body: Some("body".into()),
            body_is_base64: false,
            timeout_ms: 0,
            interactive: false,
            binary: false,
            allow_cors: false,
            omit_credentials: false,
            include_credentials: false,
            script: None,
            stylesheet: None,
            media_probe: false,
            no_cors: false,
            redirect: Default::default(),
        };
        assert!(request.validate().is_ok());
        // Applications name their own headers; only the browser's are out of reach.
        for header in [
            "rsc",
            "next-router-state-tree",
            "if-none-match",
            "csrf-token",
        ] {
            request.headers.insert(header.into(), "1".into());
            assert!(request.validate().is_ok(), "{header}");
            request.headers.remove(header);
        }
        request.no_cors = true;
        assert!(request.validate().is_ok());
        request.method = "PUT".into();
        assert!(request.validate().is_err());
        request.method = "POST".into();
        request.no_cors = false;
        request.document_url = Some("https://fixture.invalid/a".into());
        assert!(request.validate().is_err());
        request.base = Some("assets/".into());
        assert!(request.validate().is_ok());
        for invalid in [
            "../",
            "https://user@example.com/",
            "https://example.com/../x",
            "data:,doc",
        ] {
            request.document_url = Some(invalid.into());
            assert!(request.validate().is_err(), "{invalid}");
        }
        request.document_url = None;
        request.base = None;
        for header in [
            "cookie",
            "origin",
            "x-http-method-override",
            "content-encoding",
            "host",
            "referer",
            "user-agent",
            "sec-fetch-site",
            "proxy-authorization",
            "transfer-encoding",
        ] {
            request.headers.insert(header.into(), "forged".into());
            assert!(request.validate().is_err(), "{header}");
            request.headers.remove(header);
        }
        request.body = Some("x".repeat(SCRIPT_HTTP_BODY_LIMIT + 1));
        assert!(request.validate().is_err());
        request.body = None;
        request.method = "CONNECT".into();
        assert!(request.validate().is_err());
    }

    #[test]
    fn navigation_timing_rejects_reversed_or_excessive_clock_values() {
        let mut request: RenderRequest = serde_json::from_value(serde_json::json!({
            "version": 1, "html": "", "width": 80, "javascript": true,
            "resources": {}, "base_url": "https://example.com/", "csp": []
        }))
        .unwrap();
        assert!(request.navigation_timing.is_none());
        for (start, end, script, valid) in [
            (30, 35, 40, true),
            (30, 20, 40, false),
            (30, 40, 35, false),
            (30, 40, 120_001, false),
        ] {
            request.navigation_timing = Some(NavigationTiming {
                time_origin_ms: 1_700_000_000_000,
                response_start_ms: start,
                response_end_ms: end,
                script_start_ms: script,
            });
            assert_eq!(request.validate().is_ok(), valid);
        }
    }

    #[test]
    fn imported_css_is_separate_and_shares_the_resource_budget() {
        let mut request: RenderRequest = serde_json::from_value(serde_json::json!({
            "version": 1, "html": "", "width": 80, "javascript": false,
            "resources": {"main.css":"abc"}, "base_url": "https://example.com/", "csp": []
        }))
        .unwrap();
        request
            .style_imports
            .roots
            .insert("main.css".into(), "https://example.com/main.css".into());
        request.style_imports.bodies.insert(
            "https://example.com/nested.css".into(),
            "x".repeat(request.limits.resource_bytes - 3),
        );
        request.validate().unwrap();
        assert_eq!(request.resources.len(), 1);
        let payload = Command::<&RenderRequest>::Render { request: &request };
        let wire = encode_request(&Envelope { id: 1, payload }, request.limits.mode).unwrap();
        let decoded: Envelope = serde_json::from_slice(&wire).unwrap();
        let Command::Render { request: received } = decoded.payload else {
            panic!("unexpected command")
        };
        assert_eq!(received.resource_size(), request.limits.resource_bytes);
        request
            .style_imports
            .bodies
            .insert("https://example.com/extra.css".into(), "x".into());
        assert!(request.validate().is_err());
        request.style_imports.bodies.clear();
        request
            .style_imports
            .roots
            .insert("unknown.css".into(), "bad".into());
        assert!(request.validate().is_err());
        request.style_imports.roots.clear();
        for i in 0..=MAX_STYLE_IMPORTS {
            request
                .style_imports
                .bodies
                .insert(format!("https://example.com/{i}"), String::new());
        }
        assert!(request.validate().is_err());
    }

    #[test]
    fn rejects_wrong_version_and_oversized_resources() {
        let mut request = RenderRequest {
            version: 2,
            html: String::new(),
            width: 80,
            rows: 24,
            javascript: false,
            reader: false,
            pictures: false,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: Default::default(),
            limits: Default::default(),
            base_url: "https://metis.invalid/".into(),
            csp: Vec::new(),
            navigation_timing: None,
            storage: Default::default(),
            new_layout: false,
        };
        assert!(request.validate().is_err());
        request.version = 1;
        for base in [
            "example.com",
            "file:///etc/passwd",
            "https://example.com/\n",
        ] {
            request.base_url = base.into();
            assert!(request.validate().is_err(), "accepted {base:?}");
        }
        request.base_url = "https://metis.invalid/".into();
        assert!(request.validate().is_ok());
        request.resources.insert("/a".into(), "x".repeat(2_000_001));
        assert!(request.validate().is_err());
    }
}
