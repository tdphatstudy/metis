//! The DNS resolver of the HTTP clients. For requests a public page makes it never hands back
//! an address on the reader's own machine or network, so a name that is public in text cannot
//! be pointed at a private address (DNS rebinding) after the page has loaded.
use std::future::Future;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

pub(super) struct Names {
    pub(super) public_only: bool,
}

impl reqwest::dns::Resolve for Names {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        let public_only = self.public_only;
        Box::pin(Lookup::start(move || {
            // The reader configured the proxy to carry their requests. It is usually on their
            // own network; the page asked for something else.
            if !public_only || is_proxy_host(&host) {
                return Ok(repeated((host.as_str(), 0).to_socket_addrs()?.collect()));
            }
            public_addresses(&host).map(repeated)
        }))
    }
}

/// How many times a connection is started within the connect timeout.
const CONNECT_ATTEMPTS: usize = 6;

/// The same addresses again until there are enough attempts. The client shares its connect
/// timeout among the addresses it is given and goes on to the next when one does not answer.
/// Some networks lose every packet of one connection and carry the next one at once, so
/// starting over finds a way where waiting for the only address uses up the whole timeout.
///
/// The client also starts a second connection, to the other address family, when the first
/// has no answer after 0.3 s. A host with IPv4 only is given the IPv6 spelling of the same
/// addresses (`::ffff:192.0.2.1`) for that. The first connection to succeed is used.
fn repeated(addresses: Vec<SocketAddr>) -> Vec<SocketAddr> {
    let Some(first) = addresses.first() else {
        return addresses;
    };
    let (preferred, mut other): (Vec<SocketAddr>, Vec<SocketAddr>) = addresses
        .iter()
        .partition(|address| address.is_ipv4() == first.is_ipv4());
    if other.is_empty() {
        other = preferred
            .iter()
            .filter_map(|address| match address.ip() {
                IpAddr::V4(v4) => Some((v4.to_ipv6_mapped(), address.port()).into()),
                IpAddr::V6(_) => None,
            })
            .collect();
    }
    [preferred, other]
        .into_iter()
        .filter(|family| !family.is_empty())
        .flat_map(|family| {
            let rounds = CONNECT_ATTEMPTS.div_ceil(family.len());
            family.repeat(rounds)
        })
        .collect()
}

/// The host names of the proxies the environment names, as the HTTP client reads them.
fn proxy_hosts(variable: impl Fn(&str) -> Option<String>) -> Vec<String> {
    [
        "http_proxy",
        "HTTP_PROXY",
        "https_proxy",
        "HTTPS_PROXY",
        "all_proxy",
        "ALL_PROXY",
    ]
    .iter()
    .filter_map(|name| variable(name))
    .filter_map(|value| {
        let value = value.trim();
        let address = if value.contains("://") {
            value.to_owned()
        } else {
            format!("http://{value}")
        };
        let url = url::Url::parse(&address).ok()?;
        url.host_str().map(|host| host.to_ascii_lowercase())
    })
    .collect()
}

fn is_proxy_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    proxy_hosts(|name| std::env::var(name).ok()).contains(&host)
}

/// The addresses of `host` that are not private; an error when it only has private ones.
pub(super) fn public_addresses(host: &str) -> Result<Vec<SocketAddr>, std::io::Error> {
    let all: Vec<SocketAddr> = (host, 0).to_socket_addrs()?.collect();
    let kept: Vec<SocketAddr> = all
        .iter()
        .copied()
        .filter(|address| !is_private(address.ip()))
        .collect();
    if kept.is_empty() && !all.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("{host} resolves to a private address"),
        ));
    }
    Ok(kept)
}

type Outcome = Result<Vec<SocketAddr>, std::io::Error>;
struct Shared {
    outcome: Option<Outcome>,
    waker: Option<Waker>,
}

/// A lookup that runs on its own thread, so a slow name server never stalls the other
/// requests the client is driving.
struct Lookup(Arc<Mutex<Shared>>);

impl Lookup {
    fn start(work: impl FnOnce() -> Outcome + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            outcome: None,
            waker: None,
        }));
        let handle = shared.clone();
        std::thread::spawn(move || {
            let outcome = work();
            let mut state = handle.lock().unwrap_or_else(|e| e.into_inner());
            state.outcome = Some(outcome);
            if let Some(waker) = state.waker.take() {
                waker.wake();
            }
        });
        Self(shared)
    }
}

impl Future for Lookup {
    type Output = Result<reqwest::dns::Addrs, Box<dyn std::error::Error + Send + Sync>>;
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match state.outcome.take() {
            Some(Ok(addresses)) => Poll::Ready(Ok(Box::new(addresses.into_iter()))),
            Some(Err(error)) => Poll::Ready(Err(Box::new(error))),
            None => {
                state.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

pub(crate) fn is_private_host(url: &url::Url) -> bool {
    // A page may not name the reader's proxy as something to fetch from.
    if url.host_str().is_some_and(is_proxy_host) {
        return true;
    }
    match url.host() {
        Some(url::Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost"
                || [".localhost", ".local", ".internal", ".home.arpa"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        Some(url::Host::Ipv4(address)) => is_private(address.into()),
        Some(url::Host::Ipv6(address)) => is_private(address.into()),
        None => false,
    }
}

fn private_v4(address: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_unspecified()
        || address.is_broadcast()
        // Carrier-grade NAT, 100.64.0.0/10.
        || (a == 100 && (64..128).contains(&b))
}
fn is_private(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => private_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(mapped) => private_v4(mapped),
            None => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_unique_local()
                    || v6.is_unicast_link_local()
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Wake;

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = Box::pin(future);
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut context = Context::from_waker(&waker);
        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
                return value;
            }
            std::thread::park_timeout(std::time::Duration::from_secs(5));
        }
    }
    fn lookup(host: &'static str) -> Result<Vec<SocketAddr>, String> {
        block_on(Lookup::start(move || public_addresses(host)))
            .map(|addresses| addresses.collect())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn a_connection_is_started_several_times_within_the_timeout() {
        let list = |text: &str| -> Vec<SocketAddr> {
            text.split(' ').map(|a| a.parse().unwrap()).collect()
        };
        // One IPv4 address: six attempts, and six beside them in the other spelling.
        assert_eq!(
            repeated(list("192.0.2.1:0")),
            [
                list("192.0.2.1:0").repeat(6),
                list("[::ffff:192.0.2.1]:0").repeat(6)
            ]
            .concat()
        );
        // Every address before any of them again, and the preferred family first.
        assert_eq!(
            repeated(list("[2001:db8::1]:0 192.0.2.1:0 192.0.2.2:0 192.0.2.3:0")),
            [
                list("[2001:db8::1]:0").repeat(6),
                list("192.0.2.1:0 192.0.2.2:0 192.0.2.3:0").repeat(2)
            ]
            .concat()
        );
        let many: Vec<_> = (1..=9)
            .map(|n| SocketAddr::from(([0x2001, 0xdb8, 0, 0, 0, 0, 0, n], 0)))
            .collect();
        assert_eq!(repeated(many.clone()), many);
        assert!(repeated(Vec::new()).is_empty());
        // The other spelling of a private address is just as private.
        assert!(is_private("::ffff:192.168.1.1".parse().unwrap()));
    }

    #[test]
    fn proxy_hosts_come_from_the_usual_variables() {
        let hosts = proxy_hosts(|name| match name {
            "http_proxy" => Some("http://user:secret@Proxy.Corp:3128/".into()),
            "HTTPS_PROXY" => Some("localhost:8080".into()),
            "ALL_PROXY" => Some("  ".into()),
            _ => None,
        });
        assert_eq!(hosts, ["proxy.corp", "localhost"]);
    }

    #[test]
    fn a_name_that_resolves_to_the_local_machine_is_refused() {
        let error = lookup("localhost").unwrap_err();
        assert!(error.contains("resolves to a private address"), "{error}");
    }

    #[test]
    fn address_literals_are_judged_by_the_address() {
        for host in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.9",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
        ] {
            assert!(lookup(host).is_err(), "{host}");
        }
        assert_eq!(
            lookup("93.184.216.34").unwrap(),
            vec!["93.184.216.34:0".parse::<SocketAddr>().unwrap()]
        );
        assert_eq!(
            lookup("2606:2800:220:1::1").unwrap().len(),
            1,
            "public IPv6 passes"
        );
    }

    #[test]
    fn a_name_that_does_not_exist_fails_without_a_panic() {
        assert!(lookup("no-such-host.invalid").is_err());
    }

    #[test]
    fn private_addresses_cover_the_ranges_a_rebinding_attack_aims_at() {
        let private = |text: &str| is_private(text.parse().unwrap());
        for address in [
            "127.0.0.1",
            "127.9.9.9",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "255.255.255.255",
            "100.64.0.1",
            "100.127.255.255",
            "::1",
            "::",
            "fc00::1",
            "fd12::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
        ] {
            assert!(private(address), "{address} should be private");
        }
        for address in [
            "8.8.8.8",
            "172.32.0.1",
            "172.15.255.255",
            "100.63.255.255",
            "100.128.0.1",
            "93.184.216.34",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(!private(address), "{address} should be public");
        }
    }
}
