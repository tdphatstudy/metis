use super::private_network_blocked;

fn blocked(document: &str, target: &str) -> bool {
    private_network_blocked(
        &url::Url::parse(document).unwrap(),
        &url::Url::parse(target).unwrap(),
    )
}

#[test]
fn a_public_page_cannot_reach_loopback_private_or_local_addresses() {
    for target in [
        "http://127.0.0.1/",
        "http://127.255.255.254:8080/x",
        "http://0.0.0.0/",
        "http://10.1.2.3/",
        "http://172.16.0.1/",
        "http://172.31.255.255/",
        "http://192.168.1.1/",
        "http://169.254.169.254/latest/meta-data",
        "http://100.64.0.1/",
        "http://[::1]/",
        "http://[::]/",
        "http://[fc00::1]/",
        "http://[fd12:3456::1]/",
        "http://[fe80::1]/",
        "http://[::ffff:127.0.0.1]/",
        "http://[::ffff:192.168.0.1]/",
        "http://localhost/",
        "http://LOCALHOST./",
        "http://app.localhost/",
        "http://printer.local/",
        "http://db.internal/",
        "http://router.home.arpa/",
    ] {
        assert!(blocked("https://example.com/page", target), "{target}");
    }
}

#[test]
fn a_public_page_may_reach_public_addresses() {
    for target in [
        "https://cdn.example.com/a.js",
        "http://93.184.216.34/",
        "http://172.32.0.1/",
        "http://100.128.0.1/",
        "http://[2606:4700::1111]/",
        "https://notlocalhost.com/",
        "https://localhost.example.com/",
        "https://mylocal.example/",
    ] {
        assert!(!blocked("https://example.com/page", target), "{target}");
    }
}

#[test]
fn a_page_on_a_private_address_may_reach_its_neighbours() {
    for document in [
        "http://127.0.0.1:3000/",
        "http://localhost:8080/",
        "http://192.168.1.20/",
        "http://[::1]:9000/",
        "http://wiki.internal/",
    ] {
        assert!(
            !blocked(document, "http://127.0.0.1:9999/api"),
            "{document}"
        );
        assert!(!blocked(document, "http://10.0.0.5/"), "{document}");
        assert!(!blocked(document, "https://example.com/"), "{document}");
    }
}
