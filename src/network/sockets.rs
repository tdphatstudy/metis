//! WebSockets of page scripts. The worker only names an address and exchanges bounded
//! messages; the connection, its rules and its cookies stay here. Each socket has a thread.
use super::{http_url, private_network_blocked, script_http::Realm, Broker};
use crate::protocol::{SocketAction, SocketEvent, SOCKET_MESSAGE_IN, SOCKET_MESSAGE_OUT};
use anyhow::{bail, Context, Result};
use base64::Engine as _;
use std::{
    collections::{BTreeMap, BTreeSet},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use tungstenite::{
    client::IntoClientRequest,
    http::{header, HeaderValue},
    protocol::{frame::coding::CloseCode, CloseFrame, WebSocketConfig},
    stream::MaybeTlsStream,
    Error, HandshakeError, Message, WebSocket,
};

const MAX_SOCKETS: usize = 8;
/// Socket threads of all documents, counting those still closing.
const MAX_THREADS: usize = 24;
const CONNECT: Duration = Duration::from_secs(15);
const CLOSING: Duration = Duration::from_secs(5);
/// How long a read waits before the thread looks for something to send.
const TURN: Duration = Duration::from_millis(40);
/// Received data the page has not taken yet; above it the connection is not read.
const BACKLOG: usize = 2 * SOCKET_MESSAGE_IN;
/// Data the page sent that the network has not taken yet.
const UNSENT: usize = 4 * SOCKET_MESSAGE_OUT;
/// Payload handed to the page in one tick, so one script turn stays short.
const DELIVERY: usize = SOCKET_MESSAGE_IN;
const DELIVERY_EVENTS: usize = 64;
/// Counted for every message, so that empty ones are bounded too.
const OVERHEAD: usize = 1024;

enum Outgoing {
    Data(Message),
    Close(Option<CloseFrame>),
}
struct Handle {
    outgoing: mpsc::Sender<Outgoing>,
    unsent: Arc<AtomicUsize>,
    backlog: Arc<AtomicUsize>,
}
pub(super) struct Sockets {
    realm: Realm,
    open: BTreeMap<u32, Handle>,
    abandoned: Arc<AtomicBool>,
    threads: Arc<()>,
    sender: mpsc::Sender<SocketEvent>,
    received: mpsc::Receiver<SocketEvent>,
    held: Option<SocketEvent>,
    /// Paused documents whose connections were dropped and that were not told yet.
    lost: BTreeSet<Realm>,
}
impl Default for Sockets {
    fn default() -> Self {
        let (sender, received) = mpsc::channel();
        Self {
            realm: (0, 0),
            open: BTreeMap::new(),
            abandoned: Arc::default(),
            threads: Arc::default(),
            sender,
            received,
            held: None,
            lost: BTreeSet::new(),
        }
    }
}
impl Sockets {
    pub(super) fn abandon(&mut self) {
        self.abandoned.store(true, Ordering::Release);
        let mut lost = std::mem::take(&mut self.lost);
        if !self.open.is_empty() {
            lost.insert(self.realm);
            if lost.len() > 64 {
                lost.pop_first();
            }
        }
        *self = Self {
            threads: self.threads.clone(),
            lost,
            ..Self::default()
        };
    }
    /// The next reports for the page, a bounded amount at a time.
    fn batch(&mut self) -> Vec<SocketEvent> {
        let (mut events, mut size) = (Vec::new(), 0);
        while events.len() < DELIVERY_EVENTS {
            let Some(event) = self.held.take().or_else(|| self.received.try_recv().ok()) else {
                break;
            };
            if size > 0 && size + event.size() > DELIVERY {
                self.held = Some(event);
                break;
            }
            size += event.size();
            match &event {
                SocketEvent::Text { id, .. } | SocketEvent::Binary { id, .. } => {
                    if let Some(handle) = self.open.get(id) {
                        handle
                            .backlog
                            .fetch_sub(event.size() + OVERHEAD, Ordering::AcqRel);
                    }
                }
                SocketEvent::Close { id, .. } => {
                    self.open.remove(id);
                }
                _ => {}
            }
            events.push(event);
        }
        events
    }
}

/// The same address as an HTTP one, for the rules that are written in those terms.
fn as_http(url: &url::Url) -> Result<url::Url> {
    let rest = match url.scheme() {
        "ws" | "wss" => &url.as_str()[2..],
        _ => bail!("the address is not a WebSocket one"),
    };
    let http = url::Url::parse(&format!("http{rest}"))?;
    http_url(&http)?;
    Ok(http)
}

/// Whether the environment sends requests for this address through a proxy.
fn proxied(url: &url::Url) -> bool {
    needs_proxy(url, |name| std::env::var(name).ok())
}
fn needs_proxy(url: &url::Url, variable: impl Fn(&str) -> Option<String>) -> bool {
    let set = |name: &str| {
        [name.to_owned(), name.to_ascii_uppercase()]
            .iter()
            .any(|name| variable(name).is_some_and(|value| !value.trim().is_empty()))
    };
    if !set(&format!("{}_proxy", url.scheme())) && !set("all_proxy") {
        return false;
    }
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    let exempt = variable("no_proxy")
        .or_else(|| variable("NO_PROXY"))
        .unwrap_or_default();
    !exempt.split(',').map(str::trim).any(|entry| {
        let entry = entry.trim_start_matches("*.").trim_start_matches('.');
        entry == "*"
            || (!entry.is_empty()
                && (host.eq_ignore_ascii_case(entry)
                    || host
                        .to_ascii_lowercase()
                        .ends_with(&format!(".{}", entry.to_ascii_lowercase()))))
    })
}

fn closed(id: u32, note: &str) -> SocketEvent {
    SocketEvent::Close {
        id,
        code: 1006,
        reason: String::new(),
        clean: false,
        note: crate::clean(note).chars().take(200).collect(),
    }
}

/// An admitted connection with everything its thread needs.
struct Job {
    url: url::Url,
    http: url::Url,
    protocols: Vec<String>,
    origin: String,
    jar: Option<Arc<crate::cookies::Jar>>,
    login: Option<super::auth::Login>,
    guarded: bool,
    abandoned: Arc<AtomicBool>,
    outgoing: mpsc::Receiver<Outgoing>,
    unsent: Arc<AtomicUsize>,
    backlog: Arc<AtomicUsize>,
}

impl Broker {
    pub(super) fn start_sockets(&mut self, actions: Vec<SocketAction>) {
        let realm = self.realm();
        if self.transfers.sockets.realm != realm {
            self.transfers.sockets.abandon();
            self.transfers.sockets.realm = realm;
        }
        for action in actions {
            let id = action.id();
            if let Err(error) = self.socket_action(action) {
                self.transfers.sockets.open.remove(&id);
                let _ = self
                    .transfers
                    .sockets
                    .sender
                    .send(closed(id, &format!("{error:#}")));
            }
        }
    }
    fn socket_action(&mut self, action: SocketAction) -> Result<()> {
        let (id, message, size) = match action {
            SocketAction::Open { id, url, protocols } => {
                return self.open_socket(id, &url, protocols)
            }
            SocketAction::Close { id, code, reason } => {
                if let Some(handle) = self.transfers.sockets.open.get(&id) {
                    let _ = handle
                        .outgoing
                        .send(Outgoing::Close(code.map(|code| CloseFrame {
                            code: CloseCode::from(code),
                            reason: reason.into(),
                        })));
                }
                return Ok(());
            }
            SocketAction::Text { id, data } => {
                let size = data.len();
                (id, Message::text(data), size)
            }
            SocketAction::Binary { id, data } => {
                let data = base64::engine::general_purpose::STANDARD.decode(data)?;
                let size = data.len();
                (id, Message::binary(data), size)
            }
        };
        if let Some(handle) = self.transfers.sockets.open.get(&id) {
            let size = size + OVERHEAD;
            if handle.unsent.fetch_add(size, Ordering::AcqRel) + size > UNSENT {
                bail!("the server does not take the page's data fast enough");
            }
            let _ = handle.outgoing.send(Outgoing::Data(message));
        }
        Ok(())
    }
    fn open_socket(&mut self, id: u32, address: &str, protocols: Vec<String>) -> Result<()> {
        let cached = self
            .cache
            .get(&self.key)
            .context("the document is no longer active")?;
        let document = url::Url::parse(&cached.url)?;
        let policy = crate::csp::Policy::new(&cached.url, &cached.request.csp);
        let mut url = url::Url::parse(address)?;
        url.set_fragment(None);
        let http = as_http(&url)?;
        if !cached.request.javascript || !policy.connect(&url) {
            bail!("blocked by the page's security policy");
        }
        if document.scheme() == "https" && url.scheme() != "wss" {
            bail!("a secure page needs a secure connection");
        }
        if private_network_blocked(&document, &http) {
            bail!("the address is on a private network");
        }
        if crate::blocklist::blocked(&http, false) {
            bail!("tracker blocked");
        }
        crate::admin::policy().check(&http)?;
        if proxied(&http) {
            // Connecting directly would go around the proxy the reader asked for.
            bail!("not available through a proxy");
        }
        let sockets = &mut self.transfers.sockets;
        if sockets.open.len() >= MAX_SOCKETS || Arc::strong_count(&sockets.threads) > MAX_THREADS {
            bail!("too many connections");
        }
        let same_site = http.origin() == document.origin();
        let (outgoing, receiver) = mpsc::channel();
        let handle = Handle {
            outgoing,
            unsent: Arc::default(),
            backlog: Arc::default(),
        };
        let job = Job {
            protocols,
            origin: document.origin().ascii_serialization(),
            // Like the page's own requests: cookies go to its own origin only.
            jar: same_site.then(|| Arc::new(self.cookies.fork(Some(&cached.url), false))),
            login: same_site.then(|| self.logins.get(&http)).flatten(),
            guarded: !super::is_private_host(&document),
            abandoned: sockets.abandoned.clone(),
            outgoing: receiver,
            unsent: handle.unsent.clone(),
            backlog: handle.backlog.clone(),
            url,
            http,
        };
        let (sender, thread) = (sockets.sender.clone(), sockets.threads.clone());
        std::thread::Builder::new()
            .name("metis-websocket".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.run(id, &sender)))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("the connection failed")));
                let _ =
                    sender.send(result.unwrap_or_else(|error| closed(id, &format!("{error:#}"))));
                drop(thread);
            })
            .context("cannot start a connection")?;
        sockets.open.insert(id, handle);
        Ok(())
    }
    /// Hand the page what arrived since the last tick.
    pub(super) fn deliver_sockets(
        &mut self,
        reply: &mut crate::protocol::Reply,
        width: usize,
    ) -> Result<()> {
        let realm = self.realm();
        if reply.navigation.is_some()
            || reply.page.as_ref().is_some_and(|page| page.focus.is_some())
            || self.transfers.sockets.realm != realm
        {
            return Ok(());
        }
        let mut events = Vec::new();
        if self.transfers.sockets.lost.remove(&realm) {
            events.push(SocketEvent::Lost);
        }
        events.extend(self.transfers.sockets.batch());
        if events.is_empty() {
            return Ok(());
        }
        let completed = self.worker_command(crate::protocol::Command::Sockets { events, width })?;
        self.start_script_http(completed.script_http);
        self.start_sockets(completed.sockets);
        super::replace_page(&mut reply.page, completed.page);
        reply.navigation = completed.navigation;
        Ok(())
    }
}

impl Job {
    fn abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Acquire)
    }
    fn dial(&self, deadline: Instant) -> Result<TcpStream> {
        let port = self
            .url
            .port_or_known_default()
            .context("the address has no port")?;
        let addresses: Vec<SocketAddr> = match self.url.host() {
            Some(url::Host::Ipv4(ip)) => vec![(ip, port).into()],
            Some(url::Host::Ipv6(ip)) => vec![(ip, port).into()],
            Some(url::Host::Domain(name)) if self.guarded => super::guard::public_addresses(name)?
                .into_iter()
                .map(|address| SocketAddr::new(address.ip(), port))
                .collect(),
            Some(url::Host::Domain(name)) => (name, port).to_socket_addrs()?.collect(),
            None => bail!("the address has no host"),
        };
        let mut last = None;
        for address in addresses.iter().take(8) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || self.abandoned() {
                break;
            }
            match TcpStream::connect_timeout(address, left.min(Duration::from_secs(5))) {
                Ok(stream) => {
                    stream.set_nodelay(true)?;
                    stream.set_read_timeout(Some(TURN))?;
                    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
                    return Ok(stream);
                }
                Err(error) => last = Some(error),
            }
        }
        match last {
            Some(error) => Err(error).context("cannot connect"),
            None => bail!("cannot connect"),
        }
    }
    fn connect(&self) -> Result<(WebSocket<MaybeTlsStream<TcpStream>>, String)> {
        let deadline = Instant::now() + CONNECT;
        let mut request = self.url.as_str().into_client_request()?;
        let headers = request.headers_mut();
        headers.insert(header::ORIGIN, HeaderValue::from_str(&self.origin)?);
        headers.insert(
            header::USER_AGENT,
            HeaderValue::from_static(metis_engine::environment::USER_AGENT),
        );
        if !self.protocols.is_empty() {
            headers.insert(
                header::SEC_WEBSOCKET_PROTOCOL,
                HeaderValue::from_str(&self.protocols.join(", "))?,
            );
        }
        if let Some(jar) = &self.jar {
            use reqwest::cookie::CookieStore as _;
            if let Some(cookies) = jar.cookies(&self.http) {
                headers.insert(header::COOKIE, cookies);
            }
        }
        if let Some(login) = &self.login {
            let pair = base64::engine::general_purpose::STANDARD
                .encode(format!("{}:{}", login.user, login.password));
            headers.insert(
                header::AUTHORIZATION,
                HeaderValue::from_str(&format!("Basic {pair}"))?,
            );
        }
        let config = WebSocketConfig::default()
            .max_message_size(Some(SOCKET_MESSAGE_IN))
            .max_frame_size(Some(SOCKET_MESSAGE_IN));
        let mut state =
            tungstenite::client_tls_with_config(request, self.dial(deadline)?, Some(config), None);
        loop {
            match state {
                Ok((socket, response)) => {
                    if self.abandoned() {
                        bail!("the page was left");
                    }
                    if let Some(jar) = &self.jar {
                        use reqwest::cookie::CookieStore as _;
                        let mut set = response.headers().get_all(header::SET_COOKIE).iter();
                        jar.set_cookies(&mut set, &self.http);
                    }
                    let protocol = response
                        .headers()
                        .get(header::SEC_WEBSOCKET_PROTOCOL)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default()
                        .to_owned();
                    return Ok((socket, protocol));
                }
                Err(HandshakeError::Interrupted(middle)) => {
                    if self.abandoned() || Instant::now() >= deadline {
                        bail!("the server did not answer in time");
                    }
                    state = middle.handshake();
                }
                Err(HandshakeError::Failure(Error::Http(response))) => {
                    bail!("the server answered {}", response.status().as_u16())
                }
                Err(HandshakeError::Failure(error)) => return Err(error.into()),
            }
        }
    }
    fn run(&self, id: u32, sender: &mpsc::Sender<SocketEvent>) -> Result<SocketEvent> {
        let (mut socket, protocol) = self.connect()?;
        let _ = sender.send(SocketEvent::Open { id, protocol });
        let mut closing: Option<Instant> = None;
        let mut said = (1005, String::new());
        // Set once the server's own close frame arrived; how its connection ends then is no error.
        let mut agreed = false;
        let finish = |said: (u16, String)| SocketEvent::Close {
            id,
            code: said.0,
            reason: said.1,
            clean: true,
            note: String::new(),
        };
        loop {
            if self.abandoned() {
                let _ = socket.close(None);
                let _ = socket.flush();
                bail!("the page was left");
            }
            while let Ok(outgoing) = self.outgoing.try_recv() {
                match outgoing {
                    Outgoing::Data(message) => {
                        let size = message.len() + OVERHEAD;
                        if closing.is_none() {
                            socket.send(message)?;
                        }
                        self.unsent.fetch_sub(size, Ordering::AcqRel);
                    }
                    Outgoing::Close(frame) => {
                        closing = Some(Instant::now());
                        match socket.close(frame) {
                            Ok(()) | Err(Error::ConnectionClosed) => {}
                            Err(error) => return Err(error.into()),
                        }
                    }
                }
            }
            if closing.is_some_and(|since| since.elapsed() > CLOSING) {
                if agreed {
                    return Ok(finish(said));
                }
                bail!("the server did not confirm closing");
            }
            // A page that is closing no longer wants data, only the end.
            if closing.is_none() && self.backlog.load(Ordering::Acquire) > BACKLOG {
                std::thread::sleep(TURN);
                continue;
            }
            let event = match socket.read() {
                Ok(Message::Text(text)) => SocketEvent::Text {
                    id,
                    data: text.as_str().to_owned(),
                },
                Ok(Message::Binary(bytes)) => SocketEvent::Binary {
                    id,
                    data: base64::engine::general_purpose::STANDARD.encode(bytes),
                },
                Ok(Message::Close(frame)) => {
                    if let Some(frame) = frame {
                        said = (frame.code.into(), frame.reason.as_str().to_owned());
                    }
                    agreed = true;
                    closing.get_or_insert_with(Instant::now);
                    continue;
                }
                Ok(_) => continue,
                Err(Error::ConnectionClosed) => return Ok(finish(said)),
                Err(Error::Io(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue
                }
                Err(_) if agreed => return Ok(finish(said)),
                Err(error) => return Err(error.into()),
            };
            if closing.is_none() {
                self.backlog
                    .fetch_add(event.size() + OVERHEAD, Ordering::AcqRel);
                let _ = sender.send(event);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_configured_proxy_is_recognized_with_its_exceptions() {
        let check = |address: &str| {
            needs_proxy(&url::Url::parse(address).unwrap(), |name| match name {
                "HTTPS_PROXY" => Some("http://proxy.corp:3128".into()),
                "no_proxy" => Some("localhost, .example.com".into()),
                _ => None,
            })
        };
        assert!(check("https://chat.test/"));
        assert!(!check("http://chat.test/"));
        assert!(!check("https://localhost/") && !check("https://ws.example.com/"));
        assert!(check("https://notexample.com/"));
    }
}
