//! Names and passwords for HTTP Basic authentication. They live in memory only, for one
//! origin each, and are sent only where the exchange is told to use them: navigations and
//! requests a document makes to its own origin.
use reqwest::{blocking::Response, header, StatusCode};
use std::{collections::BTreeMap, sync::Mutex};
use url::Url;

const MAX_ORIGINS: usize = 64;
const REALM_CHARS: usize = 80;

#[derive(Clone, PartialEq)]
pub struct Login {
    pub user: String,
    pub password: String,
}

#[derive(Default)]
pub struct Credentials(Mutex<BTreeMap<String, Login>>);

/// A server's request for a name and password, for the reader to answer.
#[derive(Clone)]
pub struct Challenge {
    /// Only the challenged URL can be retried. Never store a form in history or in the worker.
    pub url: String,
    pub post: Option<super::Submission>,
    /// The origin that asks and that would receive the answer.
    pub origin: String,
    /// The server's own words, untrusted and shortened.
    pub realm: String,
    /// It has just refused a name and password.
    pub refused: bool,
}

fn key(url: &Url) -> Option<String> {
    let origin = url.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

impl Credentials {
    pub fn get(&self, url: &Url) -> Option<Login> {
        self.0.lock().ok()?.get(&key(url)?).cloned()
    }
    /// `origin` is the one the challenge named.
    pub fn set(&self, origin: &str, login: Login) {
        if let Ok(mut known) = self.0.lock() {
            if known.len() >= MAX_ORIGINS && !known.contains_key(origin) {
                known.pop_first();
            }
            known.insert(origin.to_owned(), login);
        }
    }
    pub fn clear(&self) {
        if let Ok(mut known) = self.0.lock() {
            known.clear();
        }
    }
    /// What a document response asks for. A refused login is forgotten, so it is not sent on.
    pub fn challenge(&self, response: &Response) -> Option<Challenge> {
        if response.status() != StatusCode::UNAUTHORIZED {
            return None;
        }
        let realm = response
            .headers()
            .get_all(header::WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find_map(basic_realm)?;
        let origin = key(response.url())?;
        let refused = self
            .0
            .lock()
            .ok()
            .and_then(|mut known| known.remove(&origin))
            .is_some();
        Some(Challenge {
            url: response.url().to_string(),
            post: None,
            origin,
            realm,
            refused,
        })
    }
}

/// The realm of the Basic challenge in one header value, which may list several schemes.
fn basic_realm(value: &str) -> Option<String> {
    let mut parts = Vec::new();
    let (mut start, mut quoted, mut escaped) = (0, false, false);
    for (index, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(value[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(value[start..].trim());
    let scheme = |part: &str| {
        let (word, rest) = part.split_once(' ').unwrap_or((part, ""));
        (!word.contains('=')).then(|| (word.to_ascii_lowercase(), rest.trim().to_owned()))
    };
    let first = parts
        .iter()
        .position(|part| scheme(part).is_some_and(|(name, _)| name == "basic"))?;
    let own = scheme(parts[first]).map(|(_, rest)| rest)?;
    let realm = std::iter::once(own.as_str())
        .chain(
            parts[first + 1..]
                .iter()
                .copied()
                .take_while(|part| scheme(part).is_none()),
        )
        .find_map(|parameter| {
            let (name, value) = parameter.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("realm")
                .then(|| value.trim().trim_matches('"').replace('\\', ""))
        })
        .unwrap_or_default();
    Some(
        realm
            .chars()
            .filter(|c| !c.is_control())
            .take(REALM_CHARS)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_basic_challenge_is_answered_and_its_realm_is_plain_text() {
        for (value, realm) in [
            ("Basic", Some("")),
            (
                "basic realm=\"Staff, only\", charset=\"UTF-8\"",
                Some("Staff, only"),
            ),
            (
                "Digest realm=\"d\", nonce=\"n\", Basic realm=\"b\"",
                Some("b"),
            ),
            ("Basic charset=\"UTF-8\", Digest realm=\"d\"", Some("")),
            ("Basic realm=\"say \\\"hi\\\"\u{7}\"", Some("say \"hi\"")),
            ("Digest realm=\"Basic\"", None),
            ("Bearer", None),
            ("Negotiate, NTLM", None),
        ] {
            assert_eq!(basic_realm(value).as_deref(), realm, "{value}");
        }
        assert_eq!(
            basic_realm(&format!("Basic realm={}", "x".repeat(500)))
                .unwrap()
                .len(),
            REALM_CHARS
        );
    }

    #[test]
    fn a_login_belongs_to_one_origin() {
        let known = Credentials::default();
        let login = Login {
            user: "u".into(),
            password: "p".into(),
        };
        known.set("https://a.example", login.clone());
        let get = |address: &str| known.get(&Url::parse(address).unwrap());
        assert!(get("https://a.example/deep?x") == Some(login));
        for other in [
            "http://a.example/",
            "https://a.example:444/",
            "https://b.a.example/",
        ] {
            assert!(get(other).is_none(), "{other}");
        }
        known.clear();
        assert!(get("https://a.example/").is_none());
    }
}
