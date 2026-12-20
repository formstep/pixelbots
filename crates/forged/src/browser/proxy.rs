//! Where a run's browser may connect (spec §16.1). Chrome reaches the
//! network only through two SOCKS5 proxies forged runs on loopback for that
//! browser alone:
//!
//! - Chrome's own connections (its update, sign-in and time checks) go to
//!   one that refuses them all: a run's browser needs none of them.
//! - The page's, and those of its frames, popups and workers, all in the
//!   page's own browser context, go to the page's proxy. It decides each
//!   one, and it's the one witness of what the page reached: a host outside
//!   this Mac is noted before a byte comes from it, so it's reported with
//!   any result that could carry what came, and taints the run.
//!
//! Chrome hands the proxies names, never addresses it looked up itself, so
//! they see the host each connection is for. While the run is clean the
//! page's proxy lets every connection through. Once the run has read
//! untrusted content it lets through only this Mac (`localhost`, loopback
//! addresses) and, while a `goto` you allowed is loading, that page's host;
//! everything else is refused and noted, so the bot can be told, and the
//! connections still open anywhere else are cut.

use forge_core::browser::is_local_host;
use forge_core::descriptors::{polled, unshared};
use std::collections::{BTreeSet, HashMap};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::Notify;
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

/// How long connecting onwards may take.
const CONNECT: Duration = Duration::from_secs(15);
/// The most hosts kept between two looks, reached or refused; past it the
/// rest are one more, [`MORE`], which taints a run too.
const MAX_HOSTS: usize = 100;
/// The hosts past [`MAX_HOSTS`].
const MORE: &str = "(more hosts)";

/// Names the proxy looks up itself rather than asking DNS: tests give
/// pages "outside" names that are served on loopback.
pub type Resolve = Vec<(String, IpAddr)>;

/// What a run's page may reach, what it reached and was refused since the
/// last look, and its connections that are open. A run keeps one for as
/// long as it has a browser, across Chrome restarts.
#[derive(Debug, Default)]
pub struct Gate {
    policy: Mutex<Policy>,
    /// Told each time a connection ends.
    ended: Notify,
}

#[derive(Debug, Default)]
struct Policy {
    /// The run has read untrusted content: only this Mac, and `opening`.
    closed: bool,
    /// The host of a page you allowed a closed browser to open, while it
    /// loads.
    opening: Option<String>,
    /// The host of the last page you allowed it to open, once that page
    /// has loaded: refused, but not noted. The bot knows it's reached
    /// only while its page loads, and Chrome asks it for the page's icon
    /// as the page is done.
    opened: Option<String>,
    /// Hosts outside this Mac connected to.
    reached: BTreeSet<String>,
    /// Hosts refused.
    refused: BTreeSet<String>,
    /// Each open connection's host, and what cuts it.
    open: HashMap<u64, (String, CancellationToken)>,
    next: u64,
}

impl Policy {
    fn allows(&self, host: &str) -> bool {
        !self.closed || is_local_host(host) || self.opening.as_deref() == Some(host)
    }

    /// Let a connection to `host` through, noted, or refuse it.
    fn admit(&mut self, host: &str) -> Option<(u64, CancellationToken)> {
        if !self.allows(host) {
            if self.opened.as_deref() != Some(host) {
                note(&mut self.refused, host);
            }
            return None;
        }
        if !is_local_host(host) {
            note(&mut self.reached, host);
        }
        let cut = CancellationToken::new();
        self.next += 1;
        self.open.insert(self.next, (host.to_string(), cut.clone()));
        Some((self.next, cut))
    }

    /// Cut every open connection the policy no longer allows.
    fn cut(&mut self) {
        // Cut, but kept until it has ended: that's what `settled` waits on.
        for (host, cut) in self.open.values() {
            if !self.allows(host) {
                cut.cancel();
            }
        }
    }

    fn close(&mut self) {
        self.closed = true;
        self.cut();
    }
}

fn note(hosts: &mut BTreeSet<String>, host: &str) {
    if hosts.len() < MAX_HOSTS || hosts.contains(host) {
        hosts.insert(host.to_string());
    } else {
        hosts.insert(MORE.to_string());
    }
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, Policy> {
        self.policy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// From now on only this Mac: the run has read untrusted content.
    /// What's open anywhere else is cut; it never opens again.
    pub fn close(&self) {
        self.lock().close();
    }

    /// The hosts outside this Mac the page reached since the last call.
    /// The run has read them, so from then on the gate is closed.
    pub fn read(&self) -> BTreeSet<String> {
        let mut policy = self.lock();
        let reached = std::mem::take(&mut policy.reached);
        if !reached.is_empty() {
            policy.close();
        }
        reached
    }

    /// The hosts refused since the last call.
    pub fn take_refused(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.lock().refused)
    }

    /// Let a closed browser reach `host` while the guard lives: however
    /// the `goto` it's for ends, timed out or stopped too, it's closed
    /// again, and what it opened to `host` is cut.
    pub fn opening(&self, host: &str) -> Opening<'_> {
        self.lock().opening = Some(host.to_string());
        Opening { gate: self }
    }

    /// Wait until every connection the gate no longer allows has ended:
    /// after it, nothing the page does reaches them.
    pub async fn settled(&self) {
        loop {
            let ended = self.ended.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            {
                let policy = self.lock();
                if policy.open.values().all(|(host, _)| policy.allows(host)) {
                    return;
                }
            }
            ended.await;
        }
    }

    fn ended(&self, id: u64) {
        self.lock().open.remove(&id);
        self.ended.notify_waiters();
    }
}

/// A page's host a closed browser may reach, until dropped.
#[derive(Debug)]
pub struct Opening<'a> {
    gate: &'a Gate,
}

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        let mut policy = self.gate.lock();
        policy.opened = policy.opening.take();
        policy.cut();
    }
}

/// A browser's two proxies, listening on loopback until dropped; every
/// connection they have goes with them.
#[derive(Debug)]
pub struct Proxy {
    own: u16,
    page: u16,
    gate: Arc<Gate>,
    listening: JoinHandle<()>,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        // The connections are the task's, and end with it; the gate, kept
        // for the run's next browser, forgets them.
        self.listening.abort();
        let mut policy = self.gate.lock();
        for (_, (_, cut)) in policy.open.drain() {
            cut.cancel();
        }
        drop(policy);
        self.gate.ended.notify_waiters();
    }
}

impl Proxy {
    /// Listen for a browser whose page `gate` decides for.
    pub fn start(gate: Arc<Gate>, resolve: Resolve) -> std::io::Result<Self> {
        let (own, page) = (listen()?, listen()?);
        let (own_port, page_port) = (own.local_addr()?.port(), page.local_addr()?.port());
        let (deciding, resolve) = (Arc::clone(&gate), Arc::new(resolve));
        let listening = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    Ok((stream, _)) = polled(|cx| own.poll_accept(cx)) => {
                        connections.spawn(refuse(stream));
                    }
                    Ok((stream, _)) = polled(|cx| page.poll_accept(cx)) => {
                        let (gate, resolve) = (Arc::clone(&deciding), Arc::clone(&resolve));
                        connections.spawn(async move { serve(stream, &gate, &resolve).await });
                    }
                    Some(_) = connections.join_next() => {}
                    else => break,
                }
            }
        });
        Ok(Self {
            own: own_port,
            page: page_port,
            gate,
            listening,
        })
    }

    /// The port Chrome's own connections go to.
    pub fn own_port(&self) -> u16 {
        self.own
    }

    /// The port the page's connections go to.
    pub fn page_port(&self) -> u16 {
        self.page
    }
}

/// SOCKS5 replies (RFC 1928).
const SUCCEEDED: u8 = 0;
const NOT_ALLOWED: u8 = 2;
const UNREACHABLE: u8 = 4;
const COMMAND_UNSUPPORTED: u8 = 7;
const ADDRESS_UNSUPPORTED: u8 = 8;

/// The host and port a client asks to connect to; or nothing, answered
/// already, for anything but a CONNECT of a name or an address, or a client
/// that doesn't speak SOCKS5. The whole request is read before it's
/// answered.
async fn request(client: &mut TcpStream) -> std::io::Result<Option<(String, u16)>> {
    let mut head = [0u8; 2];
    client.read_exact(&mut head).await?;
    if head[0] != 5 {
        return Ok(None);
    }
    let mut methods = vec![0u8; usize::from(head[1])];
    client.read_exact(&mut methods).await?;
    // No authentication: it listens on loopback for one browser.
    client.write_all(&[5, 0]).await?;
    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;
    let host = match request[3] {
        1 => {
            let mut ip = [0u8; 4];
            client.read_exact(&mut ip).await?;
            Ipv4Addr::from(ip).to_string()
        }
        3 => {
            let mut len = [0u8; 1];
            client.read_exact(&mut len).await?;
            let mut name = vec![0u8; usize::from(len[0])];
            client.read_exact(&mut name).await?;
            String::from_utf8_lossy(&name).to_ascii_lowercase()
        }
        4 => {
            let mut ip = [0u8; 16];
            client.read_exact(&mut ip).await?;
            Ipv6Addr::from(ip).to_string()
        }
        _ => {
            reply(client, ADDRESS_UNSUPPORTED).await?;
            return Ok(None);
        }
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port).await?;
    // Only CONNECT: no BIND, no UDP ASSOCIATE.
    if request[1] != 1 {
        reply(client, COMMAND_UNSUPPORTED).await?;
        return Ok(None);
    }
    Ok(Some((host, u16::from_be_bytes(port))))
}

/// One of Chrome's own connections: refused, wherever it's for.
async fn refuse(mut client: TcpStream) -> std::io::Result<()> {
    if request(&mut client).await?.is_some() {
        reply(&mut client, NOT_ALLOWED).await?;
    }
    Ok(())
}

/// One of the page's connections: the request, the decision, then the
/// bytes both ways, until either end closes or the gate cuts it.
async fn serve(mut client: TcpStream, gate: &Gate, resolve: &Resolve) -> std::io::Result<()> {
    let Some((host, port)) = request(&mut client).await? else {
        return Ok(());
    };
    let admitted = gate.lock().admit(&host);
    let Some((id, cut)) = admitted else {
        return reply(&mut client, NOT_ALLOWED).await;
    };
    let connected = async {
        let Some(mut upstream) = connect(&host, port, resolve).await else {
            return reply(&mut client, UNREACHABLE).await;
        };
        reply(&mut client, SUCCEEDED).await?;
        tokio::io::copy_bidirectional(&mut client, &mut upstream)
            .await
            .map(drop)
    };
    let result = tokio::select! {
        // Cut first: once it's cut, not another byte.
        biased;
        () = cut.cancelled() => Ok(()),
        result = connected => result,
    };
    // Closed before it's reported ended: once the gate has settled, what
    // it cut is closed, not just quiet.
    drop(client);
    gate.ended(id);
    result
}

async fn reply(client: &mut TcpStream, code: u8) -> std::io::Result<()> {
    client.write_all(&[5, code, 0, 1, 0, 0, 0, 0, 0, 0]).await
}

/// Connect to `host`: this Mac's names never through DNS, others as given
/// in `resolve` or looked up.
async fn connect(host: &str, port: u16, resolve: &Resolve) -> Option<TcpStream> {
    let addresses: Vec<SocketAddr> = if host == "localhost" {
        vec![
            (Ipv4Addr::LOCALHOST, port).into(),
            (Ipv6Addr::LOCALHOST, port).into(),
        ]
    } else if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        vec![(ip, port).into()]
    } else if let Some((_, ip)) = resolve.iter().find(|(name, _)| name == host) {
        vec![(*ip, port).into()]
    } else {
        tokio::time::timeout(CONNECT, tokio::net::lookup_host((host, port)))
            .await
            .ok()?
            .ok()?
            .collect()
    };
    for address in addresses {
        if let Ok(Ok(stream)) = tokio::time::timeout(CONNECT, connect_to(address)).await {
            return Some(stream);
        }
    }
    None
}

/// Connect to `address`, its socket made under the lock.
async fn connect_to(address: SocketAddr) -> std::io::Result<TcpStream> {
    let socket = unshared(|| match address {
        SocketAddr::V4(_) => TcpSocket::new_v4(),
        SocketAddr::V6(_) => TcpSocket::new_v6(),
    })?;
    socket.connect(address).await
}

/// Listen on a free port of this Mac's own.
fn listen() -> std::io::Result<TcpListener> {
    let listener = unshared(|| std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
    listener.set_nonblocking(true)?;
    TcpListener::from_std(listener)
}

#[cfg(test)]
mod tests;
