//! `forge-phone` for the iPhone app (docs/spec-relay.md §4.3).
//!
//! What `UniFFI` exports and nothing else: each is a call to `forge-phone`,
//! which decides. No `unsafe` is written here by hand.

mod relay;

pub use relay::{CloseReason, RelayRefusal, RelayWire, close_reason, relay_refusal, relay_wire};

use forge_phone::answer::{Answer, Answered, RequestId};
use forge_phone::keys::{KeyHash, PublicKey, SignError, Signs};
use forge_phone::pairing::{self, PairingSecret};
use forge_phone::relay::Hex;
use forge_phone::{Channel, Error};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

uniffi::setup_scaffolding!();

/// Why a call was refused. The cases of `forge_phone::Error`, and two for
/// what the app hands in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum PhoneError {
    #[error("the other end has another key than the one expected")]
    WrongKey,
    #[error("no safe connection: {0}")]
    Handshake(String),
    #[error("the connection isn't open yet")]
    NotOpen,
    #[error("a line is longer than 6 MiB")]
    LineTooLong,
    #[error("a line isn't one line of text")]
    NotText,
    #[error("too much waits to be sent")]
    Full,
    #[error("the connection is closed")]
    Closed,
    #[error("this end's key didn't sign")]
    Signing,
    /// What's wrong with a pairing code, in words to show.
    #[error("{0}")]
    BadCode(String),
    /// Bytes or an id that aren't what they should be: a mistake of the app.
    #[error("{0}")]
    BadValue(String),
}

impl From<Error> for PhoneError {
    fn from(why: Error) -> Self {
        match why {
            Error::WrongKey => Self::WrongKey,
            Error::Handshake(why) => Self::Handshake(why),
            Error::NotOpen => Self::NotOpen,
            Error::LineTooLong => Self::LineTooLong,
            Error::NotText => Self::NotText,
            Error::Full => Self::Full,
            Error::Closed => Self::Closed,
            Error::Signing => Self::Signing,
        }
    }
}

/// Whatever a signer in Swift throws that isn't a [`PhoneError`].
impl From<uniffi::UnexpectedUniFFICallbackError> for PhoneError {
    fn from(_: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Signing
    }
}

/// The phone's connection key, which the Secure Enclave holds.
///
/// It's called while a [`PhoneChannel`] works, so it must not call that
/// channel back.
#[uniffi::export(with_foreign)]
pub trait PhoneSigner: Send + Sync {
    /// Its `SubjectPublicKeyInfo` in DER.
    fn public_key(&self) -> Vec<u8>;
    /// An ECDSA P-256 signature over the SHA-256 of `message`, in DER.
    fn sign(&self, message: Vec<u8>) -> Result<Vec<u8>, PhoneError>;
}

/// A [`PhoneSigner`] as `forge-phone` asks for it.
struct Signer {
    signer: Arc<dyn PhoneSigner>,
    public: PublicKey,
}

impl Signs for Signer {
    fn public_key(&self) -> PublicKey {
        self.public
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, SignError> {
        let signature = self.signer.sign(message.to_vec());
        signature.map_err(|_why_it_threw| SignError)
    }
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Signer")
    }
}

/// The phone's end of one connection. Any thread may call it, one call at a
/// time.
#[derive(Debug, uniffi::Object)]
pub struct PhoneChannel(Mutex<Channel>);

#[uniffi::export]
impl PhoneChannel {
    /// `mac` is the hash of the Mac's key, 32 bytes.
    #[uniffi::constructor]
    pub fn new(mac: &[u8], signer: Arc<dyn PhoneSigner>) -> Result<Self, PhoneError> {
        let mac = KeyHash::new(bytes(mac, "the Mac's key's hash")?);
        let public = public_key(&signer.public_key())?;
        let channel = Channel::phone(mac, Arc::new(Signer { signer, public }))?;
        Ok(Self(Mutex::new(channel)))
    }

    /// The bytes of one binary message from the relay.
    pub fn received(&self, bytes: &[u8]) -> Result<(), PhoneError> {
        Ok(self.channel().received(bytes)?)
    }

    /// The next binary message to send; none when there is none.
    pub fn to_send(&self) -> Option<Vec<u8>> {
        self.channel().to_send()
    }

    pub fn send_line(&self, line: &str) -> Result<(), PhoneError> {
        Ok(self.channel().send_line(line)?)
    }

    /// The next whole line. `Closed` is a clean end; a socket that ends
    /// while there's none was cut.
    pub fn next_line(&self) -> Result<Option<String>, PhoneError> {
        Ok(self.channel().next_line()?)
    }

    pub fn is_open(&self) -> bool {
        self.channel().is_open()
    }

    /// The Mac's public key, once open.
    pub fn mac_key(&self) -> Option<Vec<u8>> {
        self.channel().peer().map(|key| key.as_der().to_vec())
    }

    /// Start a clean end: `to_send` then gives the last bytes.
    pub fn close(&self) {
        self.channel().close();
    }
}

impl PhoneChannel {
    fn channel(&self) -> MutexGuard<'_, Channel> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What a pairing code says, and the door made from its secret.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairingCode {
    pub relay: String,
    pub place: Vec<u8>,
    pub mac: Vec<u8>,
    pub secret: Vec<u8>,
    pub door: Vec<u8>,
}

/// Never what lets a phone ask to be paired: the secret, and the door.
impl fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingCode")
            .field("relay", &self.relay)
            .field("place", &self.place)
            .field("mac", &self.mac)
            .finish_non_exhaustive()
    }
}

#[uniffi::export]
pub fn parse_pairing_code(text: &str) -> Result<PairingCode, PhoneError> {
    let code: pairing::PairingCode = text
        .parse()
        .map_err(|why: pairing::CodeError| PhoneError::BadCode(why.to_string()))?;
    Ok(PairingCode {
        relay: code.relay.to_string(),
        place: code.place.0.to_vec(),
        mac: code.mac.as_bytes().to_vec(),
        secret: code.secret.as_bytes().to_vec(),
        door: code.secret.door().0.to_vec(),
    })
}

/// The six digits both ends show. The keys are public ones in DER.
#[uniffi::export]
pub fn pairing_digits(
    mac: &[u8],
    connection_key: &[u8],
    answer_key: Option<Vec<u8>>,
    secret: &[u8],
) -> Result<String, PhoneError> {
    let answer = answer_key.map(|key| public_key(&key)).transpose()?;
    Ok(pairing::digits(
        &public_key(mac)?,
        &public_key(connection_key)?,
        answer.as_ref(),
        &PairingSecret::new(bytes(secret, "a pairing secret")?),
    ))
}

/// What a phone may answer to an ask it signs for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PhoneAnswer {
    Once,
    Deny,
}

/// The bytes the phone's answer key signs.
#[uniffi::export]
pub fn answer_message(
    mac: &[u8],
    factory: &str,
    approval: u64,
    answer: PhoneAnswer,
    shown: &[u8],
    request_id: &str,
) -> Result<Vec<u8>, PhoneError> {
    let message = Answered {
        mac: &KeyHash::new(bytes(mac, "the Mac's key's hash")?),
        factory,
        approval,
        answer: match answer {
            PhoneAnswer::Once => Answer::Once,
            PhoneAnswer::Deny => Answer::Deny,
        },
        shown: &Hex(bytes(shown, "the hash of an ask")?),
        request: RequestId::parse(request_id)
            .ok_or_else(|| PhoneError::BadValue("a request's id is a UUID".into()))?,
    }
    .message();
    message.map_err(|why| PhoneError::BadValue(why.to_string()))
}

fn bytes<const N: usize>(value: &[u8], what: &str) -> Result<[u8; N], PhoneError> {
    let bytes = <[u8; N]>::try_from(value);
    bytes.map_err(|_length| PhoneError::BadValue(format!("{what} has {N} bytes")))
}

fn public_key(der: &[u8]) -> Result<PublicKey, PhoneError> {
    PublicKey::from_der(der).map_err(|why| PhoneError::BadValue(why.to_string()))
}
