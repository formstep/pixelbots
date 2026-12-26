//! What answers at a relay's address and isn't one: it does what a test
//! tells it, right or wrong.

use forge_phone::keys::{KeyHash, MacKey, Signs};
use forge_phone::link::Way;
use forge_phone::relay::{Hex, RelayAddress};
use futures_util::{SinkExt, StreamExt};
use jiff::{SignedDuration, Timestamp};
use rustls::ServerConfig;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};

pub struct NoRelay(TcpListener);

impl NoRelay {
    pub async fn start() -> Self {
        Self(TcpListener::bind("127.0.0.1:0").await.expect("a port"))
    }

    fn port(&self) -> u16 {
        self.0.local_addr().expect("its address").port()
    }

    pub fn here(&self) -> RelayAddress {
        let address = format!("127.0.0.1:{}", self.port());
        address.parse().expect("an address")
    }

    /// It's reached there too, but not by a name of this Mac's.
    pub fn not_named_as_here(&self) -> RelayAddress {
        let address = format!("0.0.0.0:{}", self.port());
        address.parse().expect("an address")
    }

    pub fn way(&self) -> Way {
        Way {
            relay: self.here(),
            place: Hex([3; 16]),
            door: Hex([4; 16]),
            mac: KeyHash::new([5; 32]),
        }
    }

    async fn accept(&self) -> TcpStream {
        self.0.accept().await.expect("an end").0
    }

    /// Take one end's WebSocket.
    pub async fn opened(&self) -> Socket {
        let opened = accept_async(self.accept().await).await;
        Socket(opened.expect("an upgrade"))
    }

    /// Answer one request with a status, and give what it asked.
    pub async fn answers(&self, status: u16) -> String {
        let mut stream = self.accept().await;
        let mut asked = Vec::new();
        while !asked.ends_with(b"\r\n\r\n") {
            asked.push(stream.read_u8().await.expect("a whole request"));
        }
        let answer = format!(
            "HTTP/1.1 {status} So\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n"
        );
        let sent = stream.write_all(answer.as_bytes()).await;
        sent.expect("an answer sent");
        String::from_utf8(asked).expect("text")
    }

    /// Show a certificate it signed itself, and give what comes after.
    pub async fn with_a_certificate(&self) -> Vec<u8> {
        let key = MacKey::generate().expect("a key");
        let shown = vec![CertificateDer::from(certificate(&key))];
        let private = PrivatePkcs8KeyDer::from(key.to_pkcs8().expect("its key"));
        let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(shown, private.into())
            .expect("a certificate of that key");
        let stream = self.accept().await;
        let mut heard = Vec::new();
        if let Ok(mut tls) = TlsAcceptor::from(Arc::new(config)).accept(stream).await {
            // It ends with whoever asks, cleanly or not.
            let _ = tls.read_to_end(&mut heard).await;
        }
        heard
    }
}

pub struct Socket(WebSocketStream<TcpStream>);

impl Socket {
    pub async fn says(&mut self, message: Message) {
        // An end that refuses it may leave before it's all sent.
        let _ = self.0.send(message).await;
    }

    pub async fn hears(&mut self) -> Option<Message> {
        self.0
            .next()
            .await?
            .ok()
            .filter(|message| !message.is_close())
    }
}

/// An X.509 certificate for 0.0.0.0 with nothing wrong with it for Apple,
/// but that `key` signed it itself: a server's, good for two days.
fn certificate(key: &MacKey) -> Vec<u8> {
    const SEQUENCE: u8 = 0x30;
    let ecdsa_with_sha256 = der(
        SEQUENCE,
        &[&der(0x06, &[b"\x2a\x86\x48\xce\x3d\x04\x03\x02"])],
    );
    let name = [
        der(0x06, &[b"\x55\x04\x03"]),
        der(0x0c, &[b"no relay of ours"]),
    ];
    let name = der(SEQUENCE, &[&name[0], &name[1]]);
    let name = der(SEQUENCE, &[&der(0x31, &[&name])]);
    let day = SignedDuration::from_hours(24);
    let dates = [Timestamp::now() - day, Timestamp::now() + day];
    let dates = dates.map(|at| der(0x17, &[at.strftime("%y%m%d%H%M%SZ").to_string().as_bytes()]));
    let extension = |id: &[u8], value: &[u8]| {
        let value = der(0x04, &[&der(SEQUENCE, &[value])]);
        der(SEQUENCE, &[&der(0x06, &[id]), &value])
    };
    let address = extension(b"\x55\x1d\x11", &der(0x87, &[&[0; 4]]));
    let server = der(0x06, &[b"\x2b\x06\x01\x05\x05\x07\x03\x01"]);
    let server = extension(b"\x55\x1d\x25", &server);
    let body = der(
        SEQUENCE,
        &[
            &der(0xa0, &[&der(0x02, &[&[2]])]),
            &der(0x02, &[&[1]]),
            &ecdsa_with_sha256,
            &name,
            &der(SEQUENCE, &[&dates[0], &dates[1]]),
            &name,
            key.public_key().as_der(),
            &der(0xa3, &[&der(SEQUENCE, &[&address, &server])]),
        ],
    );
    let signature = key.sign(&body).expect("a signature");
    let signature = der(0x03, &[&[0], &signature]);
    der(SEQUENCE, &[&body, &ecdsa_with_sha256, &signature])
}

/// One value in DER: its tag, its length, its parts.
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let content = parts.concat();
    let length = u16::try_from(content.len()).expect("a short value");
    let [high, low] = length.to_be_bytes();
    let head = match length {
        0..=0x7f => vec![tag, low],
        0x80..=0xff => vec![tag, 0x81, low],
        _ => vec![tag, 0x82, high, low],
    };
    [head, content].concat()
}
