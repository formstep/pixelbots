//! What answers at a relay's address and isn't one: it does what a test
//! tells it, right or wrong.

use forge_phone::keys::KeyHash;
use forge_phone::link::Way;
use forge_phone::relay::{Hex, RelayAddress};
use forge_testkit::certificate::SelfSigned;
use futures_util::{SinkExt, StreamExt};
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
        let SelfSigned { der, pkcs8 } = SelfSigned::of("0.0.0.0");
        let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(der)],
                PrivatePkcs8KeyDer::from(pkcs8).into(),
            )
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
