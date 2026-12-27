//! An end of a connection that isn't forge-phone's: rustls, which shows and
//! speaks what a test tells it, and takes whatever it's shown.

use forge_phone::keys::{MacKey, PublicKey, Signs};
use forge_phone::{Channel, Error};
use rustls::client::ResolvesClientCert;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::SupportedKxGroup;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::{CertifiedKey, Signer, SigningKey};
use rustls::version::{TLS12, TLS13};
use rustls::{
    ClientConfig, ClientConnection, Connection, DigitallySignedStruct, DistinguishedName,
    HandshakeKind, NamedGroup, ServerConfig, ServerConnection, SignatureAlgorithm, SignatureScheme,
    SupportedProtocolVersion,
};
use std::io::Write;
use std::sync::Arc;

/// The protocol it says it speaks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Alpn {
    Ours,
    Other,
    None,
}

/// How an end behaves.
#[derive(Clone)]
pub struct Behavior {
    shown: Option<Arc<CertifiedKey>>,
    raw: bool,
    tls12: bool,
    alpn: Alpn,
}

/// The ways to begin a [`Behavior`].
pub struct Shows;

impl Shows {
    #[expect(non_upper_case_globals, reason = "it reads as one of the ways")]
    pub const Nothing: Behavior = Behavior {
        shown: None,
        raw: true,
        tls12: false,
        alpn: Alpn::Ours,
    };

    /// `key` and nothing wrong with it.
    pub fn key(key: &MacKey) -> Behavior {
        Self::other(&key.public_key(), key)
    }

    /// The public key `shown`, and signs with `has`.
    pub fn other(shown: &PublicKey, has: &MacKey) -> Behavior {
        let pkcs8 = has.to_pkcs8().expect("its key");
        Self::der(shown.as_der(), &pkcs8)
    }

    /// `key`, said to be a certificate.
    pub fn certificate(key: &MacKey) -> Behavior {
        Behavior {
            raw: false,
            ..Self::key(key)
        }
    }

    /// `key` inside something longer, said to be a raw key.
    pub fn wrapped(key: &MacKey) -> Behavior {
        let shown = [&[0x30, 0x5b][..], key.public_key().as_der()].concat();
        Self::der(&shown, &key.to_pkcs8().expect("its key"))
    }

    /// A key on P-384, that says it signs as one on P-256 does.
    pub fn p384() -> Behavior {
        use aws_lc_rs::encoding::AsDer;
        use aws_lc_rs::signature::{ECDSA_P384_SHA384_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
        let pair = EcdsaKeyPair::generate(&ECDSA_P384_SHA384_ASN1_SIGNING).expect("a key");
        let public = pair.public_key().as_der().expect("its public key");
        let shown = vec![CertificateDer::from(public.as_ref().to_vec())];
        Behavior {
            shown: Some(Arc::new(CertifiedKey::new(shown, Arc::new(Pretends)))),
            ..Self::Nothing
        }
    }

    fn der(shown: &[u8], pkcs8: &[u8]) -> Behavior {
        let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(pkcs8.to_vec()));
        let key = default_provider().key_provider.load_private_key(key);
        let shown = vec![CertificateDer::from(shown.to_vec())];
        let key = CertifiedKey::new(shown, key.expect("a key it can sign with"));
        Behavior {
            shown: Some(Arc::new(key)),
            ..Self::Nothing
        }
    }
}

impl Behavior {
    pub fn with_tls12(self) -> Self {
        // TLS 1.2 with a certificate, as rustls has no raw keys there.
        Self {
            tls12: true,
            raw: false,
            ..self
        }
    }

    pub fn with_alpn(self, alpn: Alpn) -> Self {
        Self { alpn, ..self }
    }

    fn version(&self) -> &'static SupportedProtocolVersion {
        if self.tls12 { &TLS12 } else { &TLS13 }
    }

    fn protocols(&self) -> Vec<Vec<u8>> {
        match self.alpn {
            Alpn::Ours => vec![b"forge-phone/1".to_vec()],
            Alpn::Other => vec![b"forge-phone/2".to_vec(), b"http/1.1".to_vec()],
            Alpn::None => Vec::new(),
        }
    }
}

pub struct OtherEnd {
    tls: Connection,
    settings: Settings,
}

/// As rustls has them when nobody says otherwise, they keep sessions and
/// give and use tickets.
enum Settings {
    Phone(Arc<ClientConfig>),
    Mac(Arc<ServerConfig>),
}

impl OtherEnd {
    pub fn phone(behavior: &Behavior) -> Self {
        let mut config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(&[behavior.version()])
            .expect("a version")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Anyone { raw: behavior.raw }))
            .with_client_cert_resolver(Arc::new(Always(behavior.clone())));
        config.alpn_protocols = behavior.protocols();
        Self::with(Settings::Phone(Arc::new(config)))
    }

    pub fn mac(behavior: &Behavior) -> Self {
        let mut config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(&[behavior.version()])
            .expect("a version")
            .with_client_cert_verifier(Arc::new(Anyone { raw: behavior.raw }))
            .with_cert_resolver(Arc::new(Always(behavior.clone())));
        config.alpn_protocols = behavior.protocols();
        Self::with(Settings::Mac(Arc::new(config)))
    }

    /// Its next connection, with what it remembers of the ones before.
    pub fn again(self) -> Self {
        Self::with(self.settings)
    }

    fn with(settings: Settings) -> Self {
        let tls = match &settings {
            Settings::Phone(config) => {
                let name = ServerName::try_from("phone.forge.invalid").expect("a name");
                ClientConnection::new(Arc::clone(config), name)
                    .expect("a client")
                    .into()
            }
            Settings::Mac(config) => ServerConnection::new(Arc::clone(config))
                .expect("a server")
                .into(),
        };
        Self { tls, settings }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        self.tls.set_buffer_limit(None);
        self.tls.writer().write_all(bytes).expect("kept");
    }

    pub fn kind(&self) -> Option<HandshakeKind> {
        self.tls.handshake_kind()
    }

    pub fn group(&self) -> Option<NamedGroup> {
        self.tls
            .negotiated_key_exchange_group()
            .map(SupportedKxGroup::name)
    }

    /// Tickets it was given to resume with.
    pub fn tickets(&self) -> u32 {
        match &self.tls {
            Connection::Client(client) => client.tls13_tickets_received(),
            Connection::Server(_) => 0,
        }
    }

    /// Hand each end what the other sends until neither has more. What the
    /// channel said the first time it refused.
    pub fn talk(&mut self, channel: &mut Channel) -> Result<(), Error> {
        let mut said = Ok(());
        loop {
            let mut quiet = true;
            let bytes = self.sends();
            if !bytes.is_empty() {
                quiet = false;
                said = said.and_then(|()| channel.received(&bytes));
            }
            while let Some(bytes) = channel.to_send() {
                quiet = false;
                self.received(&bytes);
            }
            if quiet {
                return said;
            }
        }
    }

    /// The same with another of its kind.
    pub fn talk_to(&mut self, other: &mut Self) {
        loop {
            let (mine, theirs) = (self.sends(), other.sends());
            if mine.is_empty() && theirs.is_empty() {
                return;
            }
            other.received(&mine);
            self.received(&theirs);
        }
    }

    fn sends(&mut self) -> Vec<u8> {
        let mut bytes = Vec::new();
        while self.tls.wants_write() {
            self.tls.write_tls(&mut bytes).expect("memory takes it");
        }
        bytes
    }

    /// What it thinks of them is its own affair.
    fn received(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let read = self.tls.read_tls(&mut bytes);
            if self.tls.process_new_packets().is_err() || !matches!(read, Ok(1..)) {
                return;
            }
        }
    }
}

/// Says it signs with ECDSA on P-256, and doesn't.
#[derive(Debug)]
struct Pretends;

impl SigningKey for Pretends {
    fn choose_scheme(&self, _offered: &[SignatureScheme]) -> Option<Box<dyn Signer>> {
        Some(Box::new(Self))
    }

    fn algorithm(&self) -> SignatureAlgorithm {
        SignatureAlgorithm::ECDSA
    }
}

impl Signer for Pretends {
    fn sign(&self, _message: &[u8]) -> Result<Vec<u8>, rustls::Error> {
        Ok(vec![0; 70])
    }

    fn scheme(&self) -> SignatureScheme {
        SignatureScheme::ECDSA_NISTP256_SHA256
    }
}

/// Shows what its behavior says, whoever asks.
struct Always(Behavior);

impl std::fmt::Debug for Always {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Always")
    }
}

impl ResolvesClientCert for Always {
    fn resolve(&self, _: &[&[u8]], _: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        self.0.shown.clone()
    }

    fn only_raw_public_keys(&self) -> bool {
        self.0.raw
    }

    fn has_certs(&self) -> bool {
        true
    }
}

impl ResolvesServerCert for Always {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.shown.clone()
    }

    fn only_raw_public_keys(&self) -> bool {
        self.0.raw
    }
}

/// Takes any key and any signature.
#[derive(Debug)]
struct Anyone {
    raw: bool,
}

const SCHEMES: [SignatureScheme; 1] = [SignatureScheme::ECDSA_NISTP256_SHA256];

impl ServerCertVerifier for Anyone {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        SCHEMES.to_vec()
    }

    fn requires_raw_public_keys(&self) -> bool {
        self.raw
    }
}

impl ClientCertVerifier for Anyone {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        SCHEMES.to_vec()
    }

    fn requires_raw_public_keys(&self) -> bool {
        self.raw
    }
}
