//! The two ends' TLS, as rustls does it (docs/spec-relay.md §4.2).
//!
//! TLS 1.3 alone, raw public keys both ways, one key accepted at each end,
//! and nothing carried over from one connection to the next. The settings
//! are made anew for each connection, so there's nothing they could share.

use crate::keys::{KeyHash, MacKey, PublicKey, SignError, Signs};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{AlwaysResolvesClientRawPublicKeys, Resumption};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::crypto::{
    CryptoProvider, WebPkiSupportedAlgorithms, verify_tls13_signature_with_raw_key,
};
use rustls::pki_types::{CertificateDer, ServerName, SubjectPublicKeyInfoDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{AlwaysResolvesServerRawPublicKeys, NoServerSessionStorage};
use rustls::sign::{CertifiedKey, Signer, SigningKey};
use rustls::version::TLS13;
use rustls::{
    CertificateError, ClientConfig, ClientConnection, Connection, DigitallySignedStruct,
    DistinguishedName, Error, OtherError, PeerIncompatible, ServerConfig, ServerConnection,
    SignatureAlgorithm, SignatureScheme,
};
use std::sync::Arc;

/// What both ends say they speak; an end that doesn't is refused.
pub(crate) const PROTOCOL: &[u8] = b"forge-phone/1";
/// The name rustls asks for. It's never sent and never checked.
const NAME: &str = "phone.forge.invalid";
/// The one kind of signature either end gives or takes.
const SCHEME: SignatureScheme = SignatureScheme::ECDSA_NISTP256_SHA256;

/// Whom the Mac expects on a channel.
#[derive(Debug, Clone, Copy)]
pub enum Peer {
    /// The phone whose door it came in by.
    Paired(PublicKey),
    /// On the pairing door: any P-256 key, which the Mac then knows.
    Pairing,
}

/// The phone's end: it takes only the Mac whose key has the hash `mac`.
pub(crate) fn phone(mac: KeyHash, key: Arc<dyn Signs>) -> Result<Connection, Error> {
    let provider = Arc::new(default_provider());
    let expected = Expected::new(Some(mac), &provider)?;
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(expected))
        .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(shown(key))));
    config.alpn_protocols = vec![PROTOCOL.to_vec()];
    config.enable_sni = false;
    config.resumption = Resumption::disabled();
    let name = ServerName::try_from(NAME).expect("it's a name");
    Ok(ClientConnection::new(Arc::new(config), name)?.into())
}

/// The Mac's end: a phone without a key, or with another, is refused.
pub(crate) fn mac(key: &MacKey, peer: Peer) -> Result<Connection, Error> {
    let provider = Arc::new(default_provider());
    let expected = match peer {
        Peer::Paired(phone) => Some(phone.hash()),
        Peer::Pairing => None,
    };
    let expected = Expected::new(expected, &provider)?;
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&TLS13])?
        .with_client_cert_verifier(Arc::new(expected))
        .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(shown(
            Arc::new(key.clone()),
        ))));
    config.alpn_protocols = vec![PROTOCOL.to_vec()];
    config.session_storage = Arc::new(NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    Ok(ServerConnection::new(Arc::new(config))?.into())
}

/// `key` as rustls shows it: a raw public key goes where a certificate would.
fn shown(key: Arc<dyn Signs>) -> Arc<CertifiedKey> {
    let public = CertificateDer::from(key.public_key().as_der().to_vec());
    Arc::new(CertifiedKey::new(vec![public], Arc::new(Signing(key))))
}

/// Checks the other end's key.
#[derive(Debug)]
struct Expected {
    /// The hash its key must have; any P-256 key will do if there's none.
    key: Option<KeyHash>,
    /// [`SCHEME`] alone.
    algorithms: WebPkiSupportedAlgorithms,
}

impl Expected {
    fn new(key: Option<KeyHash>, provider: &CryptoProvider) -> Result<Self, Error> {
        let all = provider.signature_verification_algorithms;
        let at = all.mapping.iter().position(|(scheme, _)| *scheme == SCHEME);
        let at = at.ok_or(PeerIncompatible::NoSignatureSchemesInCommon)?;
        let algorithms = WebPkiSupportedAlgorithms {
            mapping: &all.mapping[at..=at],
            ..all
        };
        Ok(Self { key, algorithms })
    }

    /// Whether the key it's shown is the one: before anything it signed.
    fn check(&self, shown: &CertificateDer<'_>) -> Result<(), Error> {
        let is_it = PublicKey::from_der(shown)
            .is_ok_and(|shown| self.key.is_none_or(|key| shown.hash() == key));
        if !is_it {
            return Err(CertificateError::ApplicationVerificationFailure.into());
        }
        Ok(())
    }

    fn check_signature(
        &self,
        message: &[u8],
        shown: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let key = SubjectPublicKeyInfoDer::from(shown.as_ref());
        verify_tls13_signature_with_raw_key(message, &key, signature, &self.algorithms)
    }
}

/// TLS 1.2, which no connection gets to.
fn too_old() -> Error {
    PeerIncompatible::Tls12NotOffered.into()
}

impl ServerCertVerifier for Expected {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.check(end_entity)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(too_old())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.check_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

impl ClientCertVerifier for Expected {
    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.check(end_entity)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(too_old())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.check_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }

    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

/// A [`Signs`] as rustls asks for it: the private key stays where it is.
#[derive(Debug, Clone)]
struct Signing(Arc<dyn Signs>);

impl SigningKey for Signing {
    fn choose_scheme(&self, offered: &[SignatureScheme]) -> Option<Box<dyn Signer>> {
        offered
            .contains(&SCHEME)
            .then(|| Box::new(self.clone()) as Box<dyn Signer>)
    }

    fn algorithm(&self) -> SignatureAlgorithm {
        SignatureAlgorithm::ECDSA
    }
}

impl Signer for Signing {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, Error> {
        let signature = self.0.sign(message);
        signature.map_err(|why: SignError| Error::Other(OtherError(Arc::new(why))))
    }

    fn scheme(&self) -> SignatureScheme {
        SCHEME
    }
}
