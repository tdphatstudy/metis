//! Hosts and paths that only collect telemetry or serve ads. Requests a page's
//! own scripts make to them are answered locally instead of waiting on the
//! network: each brokered request blocks the page's timers while it runs, so a
//! slow beacon stalls the whole document.

/// Registrable domains whose subdomains are blocked too.
const DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "googletagmanager.com",
    "googletagservices.com",
    "google-analytics.com",
    "analytics.google.com",
    "adservice.google.com",
    "amazon-adsystem.com",
    "adnxs.com",
    "adsrvr.org",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "scorecardresearch.com",
    "quantserve.com",
    "hotjar.com",
    "segment.io",
    "segment.com",
    "mixpanel.com",
    "amplitude.com",
    "sentry.io",
    "newrelic.com",
    "nr-data.net",
    "bugsnag.com",
    "fullstory.com",
    "optimizely.com",
    "facebook.net",
    "connect.facebook.net",
    "ads-twitter.com",
    "analytics.twitter.com",
    "snap.licdn.com",
    "px.ads.linkedin.com",
    "bat.bing.com",
    "clarity.ms",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "moatads.com",
    "doubleverify.com",
    "adsafeprotected.com",
    "chartbeat.com",
    "chartbeat.net",
    "parsely.com",
    "krxd.net",
    "demdex.net",
    "omtrdc.net",
    "2o7.net",
];
/// Telemetry endpoints on otherwise needed hosts: (host suffix, path prefix).
const PATHS: &[(&str, &str)] = &[
    ("youtube.com", "/youtubei/v1/log_event"),
    ("youtube.com", "/generate_204"),
    ("youtube.com", "/api/stats/"),
    ("youtube.com", "/ptracking"),
    ("youtube.com", "/pagead/"),
    ("youtube.com", "/csi_204"),
    ("google.com", "/gen_204"),
    ("google.com", "/pagead/"),
    ("google.com", "/js/th/"),
    ("gstatic.com", "/csi"),
];

fn on_domain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}
/// True when requesting `url` would only feed an ad or telemetry service.
pub fn blocked(url: &url::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    DOMAINS.iter().any(|domain| on_domain(&host, domain))
        || PATHS
            .iter()
            .any(|(domain, prefix)| on_domain(&host, domain) && url.path().starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::blocked;
    fn url(text: &str) -> url::Url {
        url::Url::parse(text).unwrap()
    }
    #[test]
    fn trackers_and_beacons_are_blocked_but_content_is_not() {
        for text in [
            "https://www.google-analytics.com/collect?v=1",
            "https://stats.g.doubleclick.net/j/collect",
            "https://www.youtube.com/youtubei/v1/log_event?alt=json",
            "https://www.youtube.com/generate_204",
            "https://www.google.com/gen_204?x=1",
            "https://googleads.g.doubleclick.net/pagead/id",
        ] {
            assert!(blocked(&url(text)), "{text}");
        }
        for text in [
            "https://www.youtube.com/youtubei/v1/next",
            "https://www.youtube.com/watch?v=x",
            "https://notgoogle-analytics.com/x",
            "https://example.com/generate_204",
            "https://en.wikipedia.org/w/index.php",
            "https://doubleclick.net.example.com/x",
        ] {
            assert!(!blocked(&url(text)), "{text}");
        }
    }
}
