//! Why a page has nothing to read, in words a reader can act on.
use crate::engine::Page;

/// Starts a warning the broker writes when only it can tell what happened.
const WHY: &str = "Why: ";
/// Added to a page when a script it inserted was not allowed to be used.
pub(crate) const SCRIPT_REFUSED: &str =
    "A script was refused: its server does not allow this site to use it";
/// Files a document may ask for before it is shown; more are left out.
const FILES: usize = 32;
/// Markup of the services that sit in front of a site to keep out automated clients.
const CHALLENGES: [&str; 6] = [
    "cf-chl",
    "/challenge-platform/",
    "g-recaptcha",
    "h-captcha",
    "px-captcha",
    "captcha-delivery.com",
];

/// A check meant to let only a regular browser through. It is reported, never bypassed.
/// `mitigated` is a response header by which the service says it answered in the site's place.
pub(crate) fn challenged(status: u16, mitigated: bool, html: &str) -> Option<String> {
    let marked = matches!(status, 403 | 429 | 503)
        && CHALLENGES.iter().any(|mark| html.contains(mark))
        // AWS WAF answers "accepted" or "not allowed" while its script looks at the client.
        || matches!(status, 202 | 405)
            && ["awsWaf", ".awswaf.com/"].iter().any(|mark| html.contains(mark));
    (mitigated || marked).then(|| {
        format!(
            "{WHY}the site asks for a check that only a regular browser passes (HTTP {status}). \
             Metis does not bypass it; try another source"
        )
    })
}

/// The most likely reason a page shows nothing, when there is more to say than that.
pub(crate) fn reason(page: &Page) -> Option<String> {
    let warning = |prefix: &str| page.warnings.iter().find_map(|w| w.strip_prefix(prefix));
    if let Some(why) = warning(WHY) {
        return Some(why.to_owned());
    }
    if let Some(status) = warning("HTTP ").and_then(|code| code.parse::<u16>().ok()) {
        let said = match status {
            401 => "the site asks you to sign in",
            403 => "the server refused the request",
            404 | 410 => "the server says there is no such page",
            429 => "the site is limiting requests; wait and reload",
            500..=599 => "the server failed; try again later",
            _ => "the server rejected the request",
        };
        return Some(format!("{said} (HTTP {status})"));
    }
    if page.warnings.iter().any(|w| w == SCRIPT_REFUSED) {
        return Some(
            "the site's scripts were refused: their server does not allow another site to use them"
                .into(),
        );
    }
    if page.resources.len() >= FILES {
        return Some(format!(
            "the page is built from more script and style files than Metis loads ({FILES})"
        ));
    }
    page.warnings
        .iter()
        .find(|w| w.starts_with("Script ") && w.contains(": "))
        .or_else(|| page.console.iter().find(|line| line.contains("Error: ")))
        .map(|line| {
            let line: String = line.chars().take(200).collect();
            format!("a script of the page failed: {line}")
        })
}

/// What a failed connection means, from the text of its error.
pub(crate) fn explain(error: &str) -> Option<&'static str> {
    if !error.starts_with("error sending request") {
        return None;
    }
    let error = error.to_lowercase();
    Some(
        if error.contains("dns error")
            || error.contains("failed to lookup")
            || error.contains("name resolution")
        {
            "The server name could not be looked up. Check the address for typos."
        } else if error.contains("refused") {
            "The server refused the connection."
        } else if error.contains("certificate")
            || error.contains("tls")
            || error.contains("ssl")
            || error.contains("handshake")
        {
            "A secure connection could not be set up."
        } else if error.contains("timed out") || error.contains("timeout") {
            "The server took too long to answer."
        } else if error.contains("connect") || error.contains("unreachable") {
            "Could not connect to the server."
        } else {
            return None;
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(warnings: &[&str]) -> Page {
        Page {
            warnings: warnings.iter().map(|w| (*w).to_owned()).collect(),
            ..Page::default()
        }
    }

    #[test]
    fn only_a_marked_or_declared_challenge_is_called_one() {
        let wall = "<script src=/cdn-cgi/challenge-platform/x.js></script>";
        for (status, mitigated, html, expected) in [
            (403, true, "", true),
            (202, true, "", true),
            (403, false, wall, true),
            (429, false, "<div class=g-recaptcha></div>", true),
            // An ordinary refusal, and a page that merely has a captcha on its form.
            (403, false, "<h1>Forbidden</h1>", false),
            (503, false, "<h1>Down for maintenance</h1>", false),
            (
                200,
                false,
                "<form><div class=g-recaptcha></div></form>",
                false,
            ),
            (
                202,
                false,
                "<script>window.awsWafCookieDomainList = []</script>",
                true,
            ),
            (
                405,
                false,
                "<script src=https://x.token.awswaf.com/c.js></script>",
                true,
            ),
            (202, false, "<p>Accepted for processing</p>", false),
        ] {
            let found = challenged(status, mitigated, html);
            assert_eq!(found.is_some(), expected, "{status} {mitigated} {html}");
        }
        let why = challenged(403, false, wall).unwrap();
        assert!(why.contains("HTTP 403") && why.contains("does not bypass"));
        assert_eq!(
            reason(&page(&[&why, "HTTP 403"])).unwrap(),
            why.strip_prefix(WHY).unwrap()
        );
    }

    #[test]
    fn each_cause_of_a_blank_page_has_its_own_words() {
        for (warnings, said) in [
            (&["HTTP 401"][..], "sign in (HTTP 401)"),
            (&["HTTP 403"], "refused the request (HTTP 403)"),
            (&["HTTP 404"], "no such page"),
            (&["HTTP 429"], "limiting requests"),
            (&["HTTP 502"], "server failed"),
            (&["HTTP 418"], "rejected the request (HTTP 418)"),
            (&[SCRIPT_REFUSED], "scripts were refused"),
            (&["Script 2: not a function"], "Script 2: not a function"),
        ] {
            let why = reason(&page(warnings)).unwrap();
            assert!(why.contains(said), "{warnings:?}: {why}");
        }
        let mut many = page(&[]);
        many.resources = (0..FILES)
            .map(|i| crate::engine::Resource {
                target: format!("{i}.js"),
                script: true,
                nonce: None,
                integrity: None,
                use_credentials: false,
                cors: false,
            })
            .collect();
        assert!(reason(&many).unwrap().contains("(32)"));
        let mut thrown = page(&["JavaScript not executed yet"]);
        thrown.console = vec![
            "ready".into(),
            "ReferenceError: WebAssembly is not defined".into(),
        ];
        assert!(reason(&thrown)
            .unwrap()
            .ends_with("WebAssembly is not defined"));
        assert_eq!(reason(&page(&[])), None);
        assert_eq!(
            reason(&page(&["HTTP soon", "Resource budget reached"])),
            None
        );
    }

    #[test]
    fn connection_failures_are_put_in_words() {
        let dns = "error sending request for url (https://a.invalid/): client error: dns error";
        assert!(explain(dns).unwrap().contains("looked up"));
        assert!(explain("error sending request: operation timed out")
            .unwrap()
            .contains("too long"));
        assert_eq!(explain("Downloads blocked"), None);
    }
}
