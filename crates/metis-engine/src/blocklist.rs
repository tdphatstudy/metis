//! Local filtering for brokered script, beacon and data requests. Rejecting
//! known telemetry before dispatch leaves transfer slots free for page content.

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
    ("gstatic.com", "/csi"),
];
// These paths also serve scripts required for navigation. Filter data
// requests here, leaving anonymous HTTPS scripts subject to the usual CSP,
// CORS or explicit embedding grant, MIME, size and redirect checks.
const DATA_PATHS: &[(&str, &str)] = &[("google.com", "/js/th/")];

fn on_domain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}
/// True when requesting `url` would only feed an ad or telemetry service.
pub fn blocked(url: &url::Url, anonymous_script: bool) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.');
    let matches_path = |paths: &[(&str, &str)]| {
        paths
            .iter()
            .any(|(domain, prefix)| on_domain(host, domain) && url.path().starts_with(prefix))
    };
    let script = anonymous_script && url.scheme() == "https" && url.path().ends_with(".js");
    DOMAINS.iter().any(|domain| on_domain(host, domain))
        || matches_path(PATHS)
        || (!script && matches_path(DATA_PATHS))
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
            "https://doubleclick.net./script.js",
            "https://www.google.com/pagead/example.js",
            "https://www.google.com/js/th/beacon",
            "http://www.google.com/js/th/entry.js",
        ] {
            assert!(blocked(&url(text), false), "{text}");
            assert!(blocked(&url(text), true), "{text}");
        }
        for text in [
            "https://www.youtube.com/youtubei/v1/next",
            "https://www.youtube.com/watch?v=x",
            "https://notgoogle-analytics.com/x",
            "https://example.com/generate_204",
            "https://en.wikipedia.org/w/index.php",
            "https://doubleclick.net.example.com/x",
        ] {
            assert!(!blocked(&url(text), false), "{text}");
            assert!(!blocked(&url(text), true), "{text}");
        }
    }
    #[test]
    fn mixed_use_paths_distinguish_anonymous_scripts_from_data_requests() {
        let target = url("https://www.google.com/js/th/site.js?v=1");
        assert!(!blocked(&target, true));
        assert!(blocked(&target, false));
    }
}
