use super::*;

/// A SOCKS5 greeting, then `request` as it's given; the reply's code, if
/// one came, and the connection.
async fn raw(port: u16, request: &[u8]) -> (Option<u8>, TcpStream) {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .expect("the proxy listens");
    s.write_all(&[5, 1, 0]).await.expect("a greeting");
    let mut greeting = [0u8; 2];
    s.read_exact(&mut greeting).await.expect("its answer");
    s.write_all(request).await.expect("a request");
    let mut reply = [0u8; 10];
    let code = s.read_exact(&mut reply).await.ok().map(|_| reply[1]);
    (code, s)
}

/// A request to `command` the name `host`.
fn named(command: u8, host: &str, port: u16) -> Vec<u8> {
    let len = u8::try_from(host.len()).expect("a short name");
    let mut request = vec![5, command, 0, 3, len];
    request.extend(host.as_bytes());
    request.extend(port.to_be_bytes());
    request
}

/// A CONNECT to the address `ip`.
fn address(ip: IpAddr, port: u16) -> Vec<u8> {
    let mut request = match ip {
        IpAddr::V4(v4) => [vec![5, 1, 0, 1], v4.octets().to_vec()].concat(),
        IpAddr::V6(v6) => [vec![5, 1, 0, 4], v6.octets().to_vec()].concat(),
    };
    request.extend(port.to_be_bytes());
    request
}

/// A SOCKS5 CONNECT to `host` through the page's proxy; its reply code.
async fn ask(proxy: &Proxy, host: &str, port: u16) -> (u8, TcpStream) {
    let (code, s) = raw(proxy.page_port(), &named(1, host, port)).await;
    (code.expect("a reply"), s)
}

/// A proxy whose page `gate` decides for, with two names outside this Mac
/// served on it.
async fn proxy(gate: &Arc<Gate>) -> Proxy {
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let resolve = vec![("evil.test".into(), loopback), ("ok.test".into(), loopback)];
    Proxy::start(Arc::clone(gate), resolve)
        .await
        .expect("it listens")
}

/// A site on this Mac that says back what it's sent, on every connection.
async fn echo() -> u16 {
    let site = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("a port");
    let port = site.local_addr().expect("its port").port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = site.accept().await {
            tokio::spawn(async move {
                let (mut r, mut w) = s.split();
                let _ = tokio::io::copy(&mut r, &mut w).await;
            });
        }
    });
    port
}

/// Whether the connection still carries bytes both ways.
async fn carries(s: &mut TcpStream) -> bool {
    if s.write_all(b"ping").await.is_err() {
        return false;
    }
    let mut back = [0u8; 4];
    let read = tokio::time::timeout(Duration::from_secs(5), s.read_exact(&mut back)).await;
    matches!(read, Ok(Ok(_))) && &back == b"ping"
}

/// Whether the gate has yet to settle, asked once: in a test's runtime no
/// connection's task runs between a cut and this, so a cut one is still
/// open and `settled` must wait for it.
async fn unsettled(gate: &Gate) -> bool {
    let settled = gate.settled();
    tokio::pin!(settled);
    std::future::poll_fn(|cx| std::task::Poll::Ready(settled.as_mut().poll(cx).is_pending())).await
}

/// Wait until what the gate no longer allows has ended, for at most 5 s.
async fn settle(gate: &Gate) {
    let settled = tokio::time::timeout(Duration::from_secs(5), gate.settled()).await;
    assert!(
        settled.is_ok(),
        "a connection the gate no longer allows is open"
    );
}

#[tokio::test]
async fn a_closed_browser_reaches_only_this_mac_and_the_page_you_allowed() {
    let port = echo().await;
    let gate = Arc::default();
    let proxy = proxy(&gate).await;
    // Clean: anywhere, and what's outside this Mac is noted.
    assert_eq!(ask(&proxy, "evil.test", port).await.0, SUCCEEDED);
    assert_eq!(ask(&proxy, "localhost", port).await.0, SUCCEEDED);
    assert_eq!(Vec::from_iter(gate.read()), ["evil.test"]);
    assert!(gate.read().is_empty());
    gate.close();
    assert_eq!(ask(&proxy, "evil.test", port).await.0, NOT_ALLOWED);
    assert_eq!(
        ask(&proxy, "localhost.evil.test", port).await.0,
        NOT_ALLOWED
    );
    assert_eq!(ask(&proxy, "localhost", port).await.0, SUCCEEDED);
    assert_eq!(ask(&proxy, "127.0.0.1", port).await.0, SUCCEEDED);
    let opening = gate.opening("ok.test");
    assert_eq!(ask(&proxy, "ok.test", port).await.0, SUCCEEDED);
    assert_eq!(ask(&proxy, "evil.test", port).await.0, NOT_ALLOWED);
    drop(opening);
    // Once its page has loaded: refused, and not news to the bot.
    assert_eq!(ask(&proxy, "ok.test", port).await.0, NOT_ALLOWED);
    let refused = Vec::from_iter(gate.take_refused());
    assert_eq!(refused, ["evil.test", "localhost.evil.test"]);
    assert!(gate.take_refused().is_empty());
    assert_eq!(
        Vec::from_iter(gate.read()),
        ["ok.test"],
        "the page was read"
    );
}

#[tokio::test]
async fn bytes_go_both_ways_once_connected() {
    let port = echo().await;
    let proxy = proxy(&Arc::default()).await;
    let (code, mut s) = ask(&proxy, "localhost", port).await;
    assert_eq!(code, SUCCEEDED);
    assert!(carries(&mut s).await);
}

#[tokio::test]
async fn a_page_that_reached_outside_closes_the_gate_as_it_is_read() {
    let port = echo().await;
    let gate = Arc::default();
    let proxy = proxy(&gate).await;
    ask(&proxy, "localhost", port).await;
    assert!(gate.read().is_empty(), "this Mac is no one else's");
    assert_eq!(ask(&proxy, "evil.test", port).await.0, SUCCEEDED);
    assert_eq!(ask(&proxy, "ok.test", port).await.0, SUCCEEDED);
    assert_eq!(Vec::from_iter(gate.read()), ["evil.test", "ok.test"]);
    assert_eq!(ask(&proxy, "ok.test", port).await.0, NOT_ALLOWED);
}

#[tokio::test]
async fn an_address_outside_this_mac_is_refused_once_closed() {
    let port = echo().await;
    let gate = Arc::default();
    let proxy = proxy(&gate).await;
    gate.close();
    for outside in ["10.0.0.1", "169.254.169.254", "::ffff:127.0.0.1", "fe80::1"] {
        let ip: IpAddr = outside.parse().expect("an address");
        let (code, _) = raw(proxy.page_port(), &address(ip, port)).await;
        assert_eq!(code, Some(NOT_ALLOWED), "{outside}");
    }
    for here in ["127.0.0.1", "::1"] {
        let ip: IpAddr = here.parse().expect("an address");
        let (code, _) = raw(proxy.page_port(), &address(ip, port)).await;
        assert_ne!(code, Some(NOT_ALLOWED), "{here}");
    }
}

#[tokio::test]
async fn only_a_socks5_connect_of_a_name_or_an_address_is_taken() {
    let port = echo().await;
    let gate = Arc::default();
    let proxy = proxy(&gate).await;
    for _ in 0..20 {
        // BIND and UDP ASSOCIATE.
        for command in [2, 3] {
            let (code, _) = raw(proxy.page_port(), &named(command, "localhost", port)).await;
            assert_eq!(code, Some(COMMAND_UNSUPPORTED), "command {command}");
        }
        // An address of a kind there's none of: its length is unknown, so
        // only the request's head is sent.
        let (code, _) = raw(proxy.page_port(), &[5, 1, 0, 9]).await;
        assert_eq!(code, Some(ADDRESS_UNSUPPORTED));
        // Not SOCKS5 (a SOCKS4 head): nothing is said back.
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, proxy.page_port()))
            .await
            .expect("the proxy listens");
        s.write_all(&[4, 1]).await.expect("a head");
        let mut said = Vec::new();
        let read = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut said)).await;
        assert!(said.is_empty() && read.is_ok(), "{read:?} {said:?}");
    }
    assert!(gate.read().is_empty());
}

#[tokio::test]
async fn chromes_own_connections_are_all_refused() {
    let port = echo().await;
    let gate = Arc::default();
    let proxy = proxy(&gate).await;
    for host in ["clients2.google.com", "accounts.google.com", "localhost"] {
        let (code, _) = raw(proxy.own_port(), &named(1, host, port)).await;
        assert_eq!(code, Some(NOT_ALLOWED), "{host}");
    }
    assert!(gate.read().is_empty(), "only the page's are noted");
}

#[tokio::test]
async fn what_was_open_is_cut_once_the_run_is_tainted_or_the_page_has_loaded() {
    let port = echo().await;
    let gate: Arc<Gate> = Arc::default();
    let proxy = proxy(&gate).await;
    let (_, mut outside) = ask(&proxy, "evil.test", port).await;
    let (_, mut here) = ask(&proxy, "localhost", port).await;
    assert!(carries(&mut outside).await && carries(&mut here).await);
    gate.close();
    assert!(unsettled(&gate).await, "settled before it was cut");
    settle(&gate).await;
    assert!(!carries(&mut outside).await, "kept open outside");
    assert!(carries(&mut here).await, "this Mac's stays");

    // A page you allowed: open while it loads, cut once it has.
    let opening = gate.opening("ok.test");
    let (_, mut allowed) = ask(&proxy, "ok.test", port).await;
    assert!(carries(&mut allowed).await);
    drop(opening);
    assert!(unsettled(&gate).await, "settled before it was cut");
    settle(&gate).await;
    assert!(!carries(&mut allowed).await, "kept open after it loaded");
    assert!(carries(&mut here).await);

    // Nothing outlives the browser.
    drop(proxy);
    settle(&gate).await;
    assert!(!carries(&mut here).await);
}

/// A run keeps its gate for its next browser: what the last one had open
/// is forgotten with it, so the next waits on none of it.
#[tokio::test]
async fn a_runs_next_browser_waits_on_nothing_the_last_had_open() {
    let port = echo().await;
    let gate: Arc<Gate> = Arc::default();
    let first = proxy(&gate).await;
    let (_, _open) = ask(&first, "evil.test", port).await;
    drop(first);
    gate.close();
    settle(&gate).await;
}

#[test]
fn past_a_hundred_hosts_the_rest_are_one_more() {
    let mut policy = Policy::default();
    for n in 0..=MAX_HOSTS {
        assert!(policy.admit(&format!("h{n}.test")).is_some());
    }
    assert!(policy.admit("h0.test").is_some());
    assert_eq!(policy.reached.len(), MAX_HOSTS + 1);
    assert!(policy.reached.contains(MORE));
    policy.close();
    for n in 0..=MAX_HOSTS {
        assert!(policy.admit(&format!("r{n}.test")).is_none());
    }
    assert_eq!(policy.refused.len(), MAX_HOSTS + 1);
    assert!(policy.refused.contains(MORE));
}
