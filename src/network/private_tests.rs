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

#[test]
fn a_public_page_cannot_rebind_a_name_to_the_local_machine_but_a_local_page_can() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buffer = [0u8; 1024];
            let _ = stream.read(&mut buffer);
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    let clients = super::exchange::Clients::new().unwrap();
    // `localhost` stands for a public name whose lookup returns 127.0.0.1.
    let target = format!("http://localhost:{port}/");
    let public = url::Url::parse("https://example.com/").unwrap();
    let blocked = clients.for_document(&public, true).get(&target).send();
    let error = format!("{:?}", blocked.expect_err("the guarded client must refuse"));
    assert!(error.contains("private address"), "{error}");
    let anonymous = clients.for_document(&public, false).get(&target).send();
    assert!(anonymous.is_err());
    let local = url::Url::parse(&format!("http://localhost:{port}/page")).unwrap();
    let answer = clients
        .for_document(&local, true)
        .get(&target)
        .send()
        .expect("a local page keeps plain DNS")
        .text()
        .unwrap();
    assert_eq!(answer, "ok");
}

#[test]
fn a_script_of_another_origin_stays_off_insecure_private_and_tracking_targets() {
    let url = |text: &str| url::Url::parse(text).unwrap();
    let document = url("https://example.com/page");
    for allowed in [
        "https://cdn.example.net/app.js",
        "https://example.com/app.js",
    ] {
        assert!(
            super::foreign_hop(&document, &url(allowed)).is_ok(),
            "{allowed}"
        );
    }
    // Each hop of a redirect is held to the same rules as the first address.
    for refused in [
        "http://cdn.example.net/app.js",
        "ftp://cdn.example.net/app.js",
        "https://127.0.0.1/app.js",
        "https://10.0.0.1/app.js",
        "https://localhost/app.js",
        "https://www.google-analytics.com/analytics.js",
    ] {
        assert!(
            super::foreign_hop(&document, &url(refused)).is_err(),
            "{refused}"
        );
    }
}

#[test]
fn a_server_may_keep_its_answers_to_its_own_origin_or_site() {
    use reqwest::header::{HeaderMap, HeaderValue};
    let url = |text: &str| url::Url::parse(text).unwrap();
    let allows = |said: &[&str], document: &str, answer: &str| {
        let mut headers = HeaderMap::new();
        for value in said {
            headers.append(
                "cross-origin-resource-policy",
                HeaderValue::from_str(value).unwrap(),
            );
        }
        super::transfer::resource_policy_allows(&headers, &url(document), &url(answer))
    };
    let page = "https://www.example.com/";
    let cdn = "https://cdn.example.com/a.js";
    let other = "https://example.net/a.js";
    assert!(allows(&[], page, other));
    assert!(allows(&["cross-origin"], page, other));
    assert!(allows(&["nonsense"], page, other));
    assert!(allows(&["same-site"], page, cdn));
    assert!(!allows(&["same-site"], page, other));
    assert!(!allows(&["same-origin"], page, cdn));
    // Said twice, or with something else, the narrower word still holds.
    assert!(!allows(&["cross-origin", "same-origin"], page, other));
    assert!(!allows(&["same-site, same-origin"], page, cdn));
    // What arrived securely is not for a page that did not.
    assert!(!allows(&["same-site"], "http://www.example.com/", cdn));
    assert!(allows(
        &["same-origin"],
        page,
        "https://www.example.com/a.js"
    ));
    // Addresses have no sites to share.
    assert!(!allows(
        &["same-site"],
        "http://10.0.0.1/",
        "http://127.0.0.1/a.js"
    ));
}
