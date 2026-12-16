//! Where a run's browser may connect (spec §16.1): every connection Chrome
//! makes, the page's and its own, goes through this SOCKS5 proxy, which
//! forged runs on loopback for that browser alone.
//!
//! Chrome hands the proxy names, never addresses it looked up itself, so the
//! proxy sees the host each connection is for. While the run is clean it
//! lets every connection through. Once the run has read untrusted content
//! it lets through only this Mac (`localhost`, loopback addresses) and, while
//! a `goto` you allowed is loading, that page's host; everything else is
//! refused and noted, so the bot can be told.

use forge_core::browser::is_local_host;
use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// How long connecting onwards may take.
const CONNECT: Duration = Duration::from_secs(15);
/// The most refused hosts kept to tell the bot about.
const MAX_REFUSED: usize = 100;

/// Names the proxy looks up itself rather than asking DNS: tests give
/// pages "outside" names that are served on loopback.
pub type Resolve = Vec<(String, IpAddr)>;

/// What may be reached now.
#[derive(Debug, Default)]
struct Policy {
    /// The run has read untrusted content: only this Mac, and `opening`.
    closed: bool,
    /// The host of a page you allowed a closed browser to open, while it
    /// loads.
    opening: Option<String>,
    /// Hosts refused since the bot was last told.
    refused: BTreeSet<String>,
}

impl Policy {
    fn allows(&mut self, host: &str) -> bool {
        if !self.closed || is_local_host(host) || self.opening.as_deref() == Some(host) {
            return true;
        }
        if self.refused.len() < MAX_REFUSED {
            self.refused.insert(host.to_string());
        }
        false
    }
}

/// A browser's proxy, listening on loopback until dropped.
#[derive(Debug)]
pub struct Proxy {
    port: u16,
    policy: Arc<Mutex<Policy>>,
    task: JoinHandle<()>,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Proxy {
    pub async fn start(resolve: Resolve) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let policy = Arc::new(Mutex::new(Policy::default()));
        let (shared, resolve) = (Arc::clone(&policy), Arc::new(resolve));
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (policy, resolve) = (Arc::clone(&shared), Arc::clone(&resolve));
                tokio::spawn(async move {
                    let _ = serve(stream, &policy, &resolve).await;
                });
            }
        });
        Ok(Self { port, policy, task })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// From now on only this Mac: the run has read untrusted content. A
    /// browser never opens again.
    pub fn close(&self) {
        self.lock().closed = true;
    }

    /// Let a closed browser reach `host` while the guard lives: however
    /// the `goto` it's for ends, timed out or stopped too, it closes again.
    pub fn opening(&self, host: &str) -> Opening<'_> {
        self.lock().opening = Some(host.to_string());
        Opening(self)
    }

    /// The hosts refused since the last call.
    pub fn take_refused(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.lock().refused)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Policy> {
        self.policy
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A page's host a closed browser may reach, until dropped.
#[derive(Debug)]
pub struct Opening<'a>(&'a Proxy);

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        self.0.lock().opening = None;
    }
}

/// SOCKS5 replies (RFC 1928).
const SUCCEEDED: u8 = 0;
const NOT_ALLOWED: u8 = 2;
const UNREACHABLE: u8 = 4;
const UNSUPPORTED: u8 = 7;

/// One connection: the greeting, the request, the decision, then the bytes
/// both ways.
async fn serve(
    mut client: TcpStream,
    policy: &Mutex<Policy>,
    resolve: &Resolve,
) -> std::io::Result<()> {
    let mut head = [0u8; 2];
    client.read_exact(&mut head).await?;
    if head[0] != 5 {
        return Ok(());
    }
    let mut methods = vec![0u8; usize::from(head[1])];
    client.read_exact(&mut methods).await?;
    // No authentication: it listens on loopback for one browser.
    client.write_all(&[5, 0]).await?;
    let mut request = [0u8; 4];
    client.read_exact(&mut request).await?;
    if request[1] != 1 {
        return reply(&mut client, UNSUPPORTED).await;
    }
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
        _ => return reply(&mut client, UNSUPPORTED).await,
    };
    let mut port = [0u8; 2];
    client.read_exact(&mut port).await?;
    let port = u16::from_be_bytes(port);
    let allowed = policy
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .allows(&host);
    if !allowed {
        return reply(&mut client, NOT_ALLOWED).await;
    }
    let Some(mut upstream) = connect(&host, port, resolve).await else {
        return reply(&mut client, UNREACHABLE).await;
    };
    reply(&mut client, SUCCEEDED).await?;
    tokio::io::copy_bidirectional(&mut client, &mut upstream).await?;
    Ok(())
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
        tokio::net::lookup_host((host, port)).await.ok()?.collect()
    };
    for address in addresses {
        if let Ok(Ok(stream)) = tokio::time::timeout(CONNECT, TcpStream::connect(address)).await {
            return Some(stream);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A SOCKS5 CONNECT to `host`; the proxy's reply code.
    async fn ask(proxy: &Proxy, host: &str, port: u16) -> (u8, TcpStream) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, proxy.port()))
            .await
            .unwrap();
        s.write_all(&[5, 1, 0]).await.unwrap();
        let mut greeting = [0u8; 2];
        s.read_exact(&mut greeting).await.unwrap();
        let mut request = vec![5, 1, 0, 3, u8::try_from(host.len()).unwrap()];
        request.extend(host.as_bytes());
        request.extend(port.to_be_bytes());
        s.write_all(&request).await.unwrap();
        let mut reply = [0u8; 10];
        s.read_exact(&mut reply).await.unwrap();
        (reply[1], s)
    }

    #[tokio::test]
    async fn a_closed_browser_reaches_only_this_mac_and_the_page_you_allowed() {
        let target = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = target.local_addr().unwrap().port();
        let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let proxy = Proxy::start(vec![
            ("evil.test".into(), loopback),
            ("ok.test".into(), loopback),
        ])
        .await
        .unwrap();
        // Clean: anywhere.
        assert_eq!(ask(&proxy, "evil.test", port).await.0, SUCCEEDED);
        proxy.close();
        assert_eq!(ask(&proxy, "evil.test", port).await.0, NOT_ALLOWED);
        assert_eq!(
            ask(&proxy, "localhost.evil.test", port).await.0,
            NOT_ALLOWED
        );
        assert_eq!(ask(&proxy, "localhost", port).await.0, SUCCEEDED);
        assert_eq!(ask(&proxy, "127.0.0.1", port).await.0, SUCCEEDED);
        let opening = proxy.opening("ok.test");
        assert_eq!(ask(&proxy, "ok.test", port).await.0, SUCCEEDED);
        assert_eq!(ask(&proxy, "evil.test", port).await.0, NOT_ALLOWED);
        drop(opening);
        assert_eq!(ask(&proxy, "ok.test", port).await.0, NOT_ALLOWED);
        let refused: Vec<String> = proxy.take_refused().into_iter().collect();
        assert_eq!(refused, ["evil.test", "localhost.evil.test", "ok.test"]);
        assert!(proxy.take_refused().is_empty());
    }

    #[tokio::test]
    async fn bytes_go_both_ways_once_connected() {
        let target = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = target.local_addr().unwrap().port();
        let echo = tokio::spawn(async move {
            let (mut s, _) = target.accept().await.unwrap();
            let mut buf = [0u8; 5];
            s.read_exact(&mut buf).await.unwrap();
            s.write_all(&buf).await.unwrap();
        });
        let proxy = Proxy::start(Vec::new()).await.unwrap();
        let (code, mut s) = ask(&proxy, "localhost", port).await;
        assert_eq!(code, SUCCEEDED);
        s.write_all(b"hello").await.unwrap();
        let mut back = [0u8; 5];
        s.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"hello");
        echo.await.unwrap();
    }
}
