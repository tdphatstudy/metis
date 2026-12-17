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
