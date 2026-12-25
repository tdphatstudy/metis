//! CSP enforcement for Metis' supported scripts, styles, forms and base URLs.
//! Unknown source expressions never grant access. Unsupported sandbox modes fail closed.
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::collections::BTreeMap;
use url::Url;
#[derive(Clone)]
pub struct Policy {
    document: Url,
    policies: Vec<BTreeMap<String, Vec<String>>>,
}
impl Policy {
    pub fn new(document: &str, values: &[String]) -> Self {
        let document = Url::parse(document)
            .unwrap_or_else(|_| Url::parse("https://metis.invalid/").expect("constant URL"));
        let mut policies = Vec::new();
        for value in values.iter().take(32) {
            // A serialized policy list is conjunctive, as are separate headers.
            for value in value.split(',') {
                let mut directives = BTreeMap::new();
                for directive in value.split(';') {
                    let mut words = directive.split_ascii_whitespace();
                    if let Some(name) = words.next() {
                        directives
                            .entry(name.to_ascii_lowercase())
                            .or_insert_with(|| words.map(str::to_owned).collect());
                    }
                }
                policies.push(directives);
            }
        }
        Self { document, policies }
    }
    fn list<'a>(policy: &'a BTreeMap<String, Vec<String>>, names: &[&str]) -> Option<&'a [String]> {
        names
            .iter()
            .find_map(|name| policy.get(*name).map(Vec::as_slice))
    }
    fn sandbox(policy: &BTreeMap<String, Vec<String>>, capability: &str) -> bool {
        policy.get("sandbox").is_none_or(|tokens| {
            tokens.iter().any(|s| s == capability)
                && tokens.iter().any(|s| s == "allow-same-origin")
        })
    }
    pub fn resource(&self, url: &Url, script: bool, nonce: Option<&str>) -> bool {
        self.resource_integrity(url, script, nonce, None)
    }
    pub fn resource_integrity(
        &self,
        url: &Url,
        script: bool,
        nonce: Option<&str>,
        integrity: Option<&str>,
    ) -> bool {
        self.fetched(url, script, nonce, integrity, true)
    }
    /// The same for a script that a running script asks for. `'strict-dynamic'` hands the trust
    /// in that script on to it, whatever its address.
    pub fn added_script(&self, url: &Url, nonce: Option<&str>, integrity: Option<&str>) -> bool {
        self.fetched(url, true, nonce, integrity, false)
    }
    fn fetched(
        &self,
        url: &Url,
        script: bool,
        nonce: Option<&str>,
        integrity: Option<&str>,
        parser_inserted: bool,
    ) -> bool {
        self.policies.iter().all(|policy| {
            if script && !Self::sandbox(policy, "allow-scripts") {
                return false;
            }
            let names = if script {
                ["script-src-elem", "script-src", "default-src"]
            } else {
                ["style-src-elem", "style-src", "default-src"]
            };
            Self::list(policy, &names).is_none_or(|sources| {
                if nonce
                    .filter(|n| valid_nonce(n))
                    .is_some_and(|nonce| sources.iter().any(|s| s == &format!("'nonce-{nonce}'")))
                {
                    return true;
                }
                if script
                    && integrity.is_some_and(|value| {
                        let hashes: Vec<_> = value
                            .split_whitespace()
                            .filter(|hash| {
                                matches!(
                                    hash.split('-').next(),
                                    Some("sha256" | "sha384" | "sha512")
                                )
                            })
                            .collect();
                        !hashes.is_empty()
                            && hashes.iter().all(|hash| {
                                sources.iter().any(|source| source == &format!("'{hash}'"))
                            })
                    })
                {
                    return true;
                }
                if script
                    && sources.iter().any(|s| s == "'strict-dynamic'")
                    && sources
                        .iter()
                        .any(|s| s.starts_with("'nonce-") || s.starts_with("'sha"))
                {
                    return !parser_inserted;
                }
                sources.iter().any(|source| self.source(source, url))
            })
        })
    }
    pub fn inline(&self, text: &str, script: bool, attribute: bool, nonce: Option<&str>) -> bool {
        self.policies.iter().all(|policy| {
            if script && !Self::sandbox(policy, "allow-scripts") {
                return false;
            }
            let names = match (script, attribute) {
                (true, true) => ["script-src-attr", "script-src", "default-src"],
                (true, false) => ["script-src-elem", "script-src", "default-src"],
                (false, true) => ["style-src-attr", "style-src", "default-src"],
                (false, false) => ["style-src-elem", "style-src", "default-src"],
            };
            Self::list(policy, &names).is_none_or(|sources| {
                let has_nonce_hash = sources.iter().any(|s| {
                    s.starts_with("'nonce-")
                        || s.starts_with("'sha256-")
                        || s.starts_with("'sha384-")
                        || s.starts_with("'sha512-")
                });
                if !has_nonce_hash && sources.iter().any(|s| s == "'unsafe-inline'") {
                    return true;
                }
                if !attribute
                    && nonce.filter(|n| valid_nonce(n)).is_some_and(|nonce| {
                        sources.iter().any(|s| s == &format!("'nonce-{nonce}'"))
                    })
                {
                    return true;
                }
                (!attribute || sources.iter().any(|s| s == "'unsafe-hashes'"))
                    && sources.iter().any(|source| hash_matches(source, text))
            })
        })
    }
    pub(crate) fn unrestricted_style_attributes(&self) -> bool {
        self.policies.iter().all(|policy| {
            Self::list(policy, &["style-src-attr", "style-src", "default-src"]).is_none_or(
                |sources| {
                    sources.iter().any(|source| source == "'unsafe-inline'")
                        && !sources.iter().any(|source| {
                            ["'nonce-", "'sha256-", "'sha384-", "'sha512-"]
                                .iter()
                                .any(|prefix| source.starts_with(prefix))
                        })
                },
            )
        })
    }
    /// Whether an inline script needs no permission of its own, else the nonces that give one.
    pub(crate) fn inline_scripts(&self) -> (bool, Vec<&str>) {
        let nonces = self.policies.iter().flat_map(|policy| {
            Self::list(policy, &["script-src-elem", "script-src", "default-src"])
                .into_iter()
                .flatten()
                .filter_map(|source| source.strip_prefix("'nonce-")?.strip_suffix('\''))
        });
        (
            self.inline("", true, false, None),
            nonces
                .filter(|nonce| self.inline("", true, false, Some(nonce)))
                .take(16)
                .collect(),
        )
    }
    pub fn eval(&self) -> bool {
        self.policies.iter().all(|policy| {
            Self::sandbox(policy, "allow-scripts")
                && Self::list(policy, &["script-src", "default-src"])
                    .is_none_or(|sources| sources.iter().any(|s| s == "'unsafe-eval'"))
        })
    }
    pub fn form(&self, target: &Url) -> bool {
        self.policies.iter().all(|policy| {
            Self::sandbox(policy, "allow-forms")
                && Self::list(policy, &["form-action"])
                    .is_none_or(|sources| sources.iter().any(|source| self.source(source, target)))
        })
    }
    /// Whether this document can originate a script navigation at all. Individual
    /// script execution still requires its nonce/hash/source policy checks.
    pub fn script_navigation(&self) -> bool {
        self.policies.iter().all(|policy| {
            Self::sandbox(policy, "allow-scripts")
                && !["script-src-elem", "script-src-attr"]
                    .iter()
                    .all(|directive| {
                        Self::list(policy, &[*directive, "script-src", "default-src"]).is_some_and(
                            |sources| sources.is_empty() || sources.iter().all(|s| s == "'none'"),
                        )
                    })
        })
    }
    /// False for a document that a sandbox directive puts in an origin of its own: it may
    /// not touch what the address's real origin stored.
    pub fn keeps_origin(&self) -> bool {
        self.policies
            .iter()
            .all(|policy| Self::sandbox(policy, "allow-same-origin"))
    }
    pub fn download(&self) -> bool {
        self.policies
            .iter()
            .all(|policy| Self::sandbox(policy, "allow-downloads"))
    }
    pub fn media(&self, target: &Url) -> bool {
        self.policies.iter().all(|policy| {
            Self::sandbox(policy, "allow-same-origin")
                && Self::list(policy, &["media-src", "default-src"])
                    .is_none_or(|sources| sources.iter().any(|source| self.source(source, target)))
        })
    }
    pub fn connect(&self, target: &Url) -> bool {
        self.policies.iter().all(|policy| {
            Self::sandbox(policy, "allow-scripts")
                && Self::sandbox(policy, "allow-same-origin")
                && Self::list(policy, &["connect-src", "default-src"])
                    .is_none_or(|sources| sources.iter().any(|source| self.source(source, target)))
        })
    }
    pub fn frame(&self, target: &Url) -> bool {
        self.policies.iter().all(|policy| {
            Self::list(policy, &["frame-src", "child-src", "default-src"])
                .is_none_or(|sources| sources.iter().any(|source| self.source(source, target)))
        })
    }
    pub fn image(&self, target: &Url) -> bool {
        self.policies.iter().all(|policy| {
            Self::sandbox(policy, "allow-same-origin")
                && Self::list(policy, &["img-src", "default-src"])
                    .is_none_or(|sources| sources.iter().any(|source| self.source(source, target)))
        })
    }
    pub fn base(&self, target: &Url) -> bool {
        if !matches!(target.scheme(), "http" | "https")
            || !target.username().is_empty()
            || target.password().is_some()
            || target.as_str().len() > 8192
        {
            return false;
        }
        self.policies.iter().all(|policy| {
            Self::list(policy, &["base-uri"])
                .is_none_or(|sources| sources.iter().any(|source| self.source(source, target)))
        })
    }
    fn source(&self, source: &str, target: &Url) -> bool {
        if target.scheme() == "data" {
            return source == "data:";
        }
        if let "ws" | "wss" = target.scheme() {
            // Compare as HTTP(S). A source that names HTTP(S) itself does not cover sockets.
            let Ok(target) = Url::parse(&format!("http{}", &target.as_str()[2..])) else {
                return false;
            };
            let socket = source
                .strip_prefix("ws")
                .filter(|rest| [":", "s:"].iter().any(|scheme| rest.starts_with(scheme)));
            let source = match socket {
                Some(rest) => format!("http{rest}"),
                None if source.starts_with("http:") || source.starts_with("https:") => {
                    return false
                }
                None => source.to_owned(),
            };
            return self.source(&source, &target);
        }
        if !matches!(target.scheme(), "http" | "https") {
            return false;
        }
        if source == "'self'" {
            return target.origin() == self.document.origin();
        }
        if source == "*" {
            return true;
        }
        if source.starts_with('\'') {
            return false;
        }
        if let Some(scheme) = source.strip_suffix(':') {
            return target.scheme() == scheme || (scheme == "http" && target.scheme() == "https");
        }
        let source = if source.contains("://") {
            source.to_owned()
        } else {
            format!("{}://{source}", self.document.scheme())
        };
        let any_port = source.contains(":*");
        let wildcard = source.contains("://*.");
        let normalized = source.replace(":*", ":65535").replace("://*.", "://");
        let Ok(allowed) = Url::parse(&normalized) else {
            return false;
        };
        if !allowed.username().is_empty() || allowed.password().is_some() {
            return false;
        }
        let scheme = allowed.scheme() == target.scheme()
            || (allowed.scheme() == "http" && target.scheme() == "https");
        let host = match (allowed.host_str(), target.host_str()) {
            (Some(a), Some(t)) => {
                if wildcard {
                    t.ends_with(&format!(".{a}"))
                } else {
                    a.eq_ignore_ascii_case(t)
                }
            }
            _ => false,
        };
        let port = any_port
            || allowed.port_or_known_default() == target.port_or_known_default()
            || (allowed.scheme() == "http"
                && allowed.port_or_known_default() == Some(80)
                && target.scheme() == "https"
                && target.port_or_known_default() == Some(443));
        let path = allowed.path();
        let path_matches = path == "/"
            || if path.ends_with('/') {
                target.path().starts_with(path)
            } else {
                target.path() == path
            };
        scheme && host && port && path_matches
    }
}
pub fn integrity_matches(metadata: &str, body: &str) -> bool {
    if metadata.trim().is_empty() {
        return true;
    }
    let rank = |token: &str| match token.split('-').next() {
        Some("sha512") => 3,
        Some("sha384") => 2,
        Some("sha256") => 1,
        _ => 0,
    };
    let strongest = metadata.split_whitespace().map(rank).max().unwrap_or(0);
    strongest > 0
        && metadata
            .split_whitespace()
            .filter(|token| rank(token) == strongest)
            .any(|token| hash_matches(&format!("'{token}'"), body))
}
fn valid_nonce(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'-' | b'_' | b'='))
}
fn hash_matches(source: &str, text: &str) -> bool {
    let Some(source) = source.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) else {
        return false;
    };
    let Some((kind, hash)) = source.split_once('-') else {
        return false;
    };
    let expected = match kind {
        "sha256" => STANDARD.encode(Sha256::digest(text.as_bytes())),
        "sha384" => STANDARD.encode(Sha384::digest(text.as_bytes())),
        "sha512" => STANDARD.encode(Sha512::digest(text.as_bytes())),
        _ => return false,
    };
    expected.trim_end_matches('=')
        == hash
            .replace('-', "+")
            .replace('_', "/")
            .trim_end_matches('=')
}
pub fn meta(document: &scraper::Html) -> Vec<String> {
    document
        .select(&scraper::Selector::parse("meta[http-equiv]").expect("selector"))
        .filter(|node| crate::html_tree::active(*node))
        .filter(|el| {
            el.value()
                .attr("http-equiv")
                .is_some_and(|s| s.eq_ignore_ascii_case("content-security-policy"))
        })
        .filter_map(|el| el.value().attr("content"))
        .take(16)
        .map(|s| s.chars().take(8192).collect())
        .collect()
}
pub fn combined(document: &scraper::Html, headers: &[String]) -> anyhow::Result<Vec<String>> {
    let mut values = headers.to_vec();
    for policy in meta(document) {
        if !values.contains(&policy) {
            values.push(policy);
        }
    }
    if values.len() > 32 {
        anyhow::bail!("Too many document security policies");
    }
    Ok(values)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn policy(values: &[&str]) -> Policy {
        Policy::new(
            "https://example.com/doc",
            &values.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    }
    #[test]
    fn media_directives_intersect_and_opaque_sandboxes_fail_closed() {
        let local = Url::parse("https://example.com/clip.webm").unwrap();
        let remote = Url::parse("https://cdn.example.net/clip.webm").unwrap();
        assert!(policy(&[]).media(&remote));
        assert!(policy(&["default-src 'self'"]).media(&local));
        assert!(!policy(&["default-src 'self'"]).media(&remote));
        assert!(!policy(&["media-src *", "media-src 'none'"]).media(&local));
        assert!(!policy(&["sandbox allow-scripts;media-src *"]).media(&local));
        assert!(!policy(&["sandbox allow-scripts;img-src *"]).image(&local));
        assert!(policy(&["sandbox allow-same-origin;media-src 'self'"]).media(&local));
    }
    #[test]
    fn socket_addresses_need_a_socket_or_schemeless_source() {
        let own = Url::parse("wss://example.com/live").unwrap();
        let other = Url::parse("wss://chat.example.net/live").unwrap();
        let allows = |value: &str, target: &Url| policy(&[value]).connect(target);
        assert!(policy(&[]).connect(&other));
        assert!(allows("connect-src 'self'", &own) && !allows("connect-src 'self'", &other));
        assert!(allows("connect-src wss:", &other) && allows("connect-src *", &other));
        assert!(allows("connect-src wss://chat.example.net", &other));
        assert!(allows("connect-src wss://*.example.net/live", &other));
        assert!(!allows("connect-src wss://chat.example.net/else", &other));
        assert!(!allows("connect-src https:", &other));
        assert!(!allows("connect-src https://chat.example.net", &other));
        assert!(!allows("default-src 'none'", &own));
    }
    #[test]
    fn image_policies_require_explicit_inline_permission_and_intersect() {
        let local = Url::parse("https://example.com/picture.png").unwrap();
        let remote = Url::parse("https://cdn.example.net/picture.png").unwrap();
        let inline = Url::parse("data:image/png;base64,AAAA").unwrap();
        assert!(policy(&[]).image(&remote));
        assert!(policy(&["default-src 'self'"]).image(&local));
        assert!(!policy(&["default-src 'self'"]).image(&remote));
        assert!(!policy(&["img-src *"]).image(&inline));
        assert!(policy(&["img-src data:"]).image(&inline));
        assert!(!policy(&["img-src 'none'"]).image(&local));
        assert!(!policy(&["img-src data:", "img-src 'self'"]).image(&inline));
    }
    #[test]
    fn strict_dynamic_trusts_what_trusted_scripts_ask_for() {
        let other = Url::parse("https://cdn.example.net/part.js").unwrap();
        let strict = policy(&["script-src 'nonce-abc' 'strict-dynamic' https:"]);
        assert!(strict.added_script(&other, None, None));
        assert!(!strict.resource(&other, true, None));
        assert!(strict.resource(&other, true, Some("abc")));
        // Every policy has to agree, and without a nonce or hash the word means nothing.
        assert!(!policy(&[
            "script-src 'nonce-abc' 'strict-dynamic'",
            "script-src 'self'"
        ])
        .added_script(&other, None, None));
        assert!(!policy(&["script-src 'strict-dynamic'"]).added_script(&other, None, None));
        assert!(!policy(&["script-src 'nonce-abc'"]).added_script(&other, Some("abd"), None));
        assert!(
            !policy(&["sandbox; script-src 'nonce-abc' 'strict-dynamic'"])
                .added_script(&other, None, None)
        );
    }
    #[test]
    fn conjunctive_sources_and_directive_fallbacks() {
        let p = policy(&[
            "default-src 'self'; script-src https://cdn.example.com",
            "script-src 'self'",
        ]);
        assert!(!p.resource(
            &Url::parse("https://cdn.example.com/a.js").unwrap(),
            true,
            None
        ));
        assert!(p.resource(
            &Url::parse("https://example.com/style.css").unwrap(),
            false,
            None
        ));
        assert!(!p.inline("hello", true, false, None));
        assert!(p.form(&Url::parse("https://other.test/").unwrap()));
    }
    #[test]
    fn nonces_hashes_and_inline_attributes() {
        let code = "document.title='ok'";
        let hash = STANDARD.encode(Sha256::digest(code.as_bytes()));
        let p = policy(&[&format!(
            "script-src 'nonce-trusted' 'sha256-{hash}' 'unsafe-inline'"
        )]);
        assert!(p.inline(code, true, false, None));
        assert!(p.inline("different", true, false, Some("trusted")));
        assert!(!p.inline("different", true, false, None));
        assert!(!p.inline(code, true, true, None));
        assert!(
            policy(&[&format!("script-src 'unsafe-hashes' 'sha256-{hash}'")])
                .inline(code, true, true, None)
        );
    }
    #[test]
    fn integrity_uses_strongest_hash_and_authorizes_external_csp_hashes() {
        let body = "document.title='trusted'";
        let hash = STANDARD.encode(Sha256::digest(body.as_bytes()));
        let metadata = format!("sha256-{hash}");
        assert!(integrity_matches(&metadata, body));
        assert!(!integrity_matches(&metadata, "changed"));
        assert!(!integrity_matches(
            &format!("{metadata} sha512-wrong"),
            body
        ));
        let p = policy(&[&format!("script-src '{metadata}'")]);
        assert!(p.resource_integrity(
            &Url::parse("https://example.com/script.js").unwrap(),
            true,
            None,
            Some(&metadata)
        ));
    }
    #[test]
    fn forms_sandbox_hosts_and_paths() {
        assert!(policy(&[]).download());
        assert!(!policy(&["sandbox allow-same-origin"]).download());
        assert!(policy(&["sandbox allow-same-origin allow-downloads"]).download());
        assert!(!policy(&[
            "sandbox allow-same-origin allow-downloads",
            "sandbox allow-same-origin"
        ])
        .download());
        assert!(!policy(&["form-action 'self'"]).form(&Url::parse("https://other.test/").unwrap()));
        assert!(!policy(&["sandbox allow-scripts"]).eval());
        let p = policy(&["script-src https://*.example.net/assets/"]);
        assert!(p.resource(
            &Url::parse("https://cdn.example.net/assets/a.js").unwrap(),
            true,
            None
        ));
        assert!(!p.resource(
            &Url::parse("https://example.net/assets/a.js").unwrap(),
            true,
            None
        ));
        assert!(!p.resource(
            &Url::parse("https://cdn.example.net/other/a.js").unwrap(),
            true,
            None
        ));
    }
}
