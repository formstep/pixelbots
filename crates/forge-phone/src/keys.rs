//! The keys of a phone and its Mac, all ECDSA on P-256 (docs/spec-relay.md
//! §4.1).
//!
//! A public key, its hash, the Mac's private key, and what signs in a
//! phone's stead. Where a key is kept is its owner's to decide.

use aws_lc_rs::constant_time::verify_slices_are_equal;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_ASN1, ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair, ParsedPublicKey,
    UnparsedPublicKey,
};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::Arc;

/// What every P-256 key's `SubjectPublicKeyInfo` starts with, before the point.
const HEADER: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];
/// The first byte of a point written with both its coordinates.
const UNCOMPRESSED: u8 = 0x04;

/// Bytes that are no key, or no key made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("not a P-256 public key as SubjectPublicKeyInfo in DER")]
    NotPublic,
    #[error("not a P-256 private key as PKCS#8")]
    NotPrivate,
    #[error("no key could be made")]
    NotMade,
}

/// A public key: a point on P-256, as a `SubjectPublicKeyInfo` in DER.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicKey([u8; PublicKey::LEN]);

impl PublicKey {
    /// Its bytes: always the same number.
    pub const LEN: usize = 91;

    pub fn from_der(der: &[u8]) -> Result<Self, KeyError> {
        let key = <[u8; Self::LEN]>::try_from(der).map_err(|_wrong_length| KeyError::NotPublic)?;
        let point = key.strip_prefix(&HEADER).ok_or(KeyError::NotPublic)?;
        // That it's on the curve, too.
        let is_point = point.first() == Some(&UNCOMPRESSED)
            && ParsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, point).is_ok();
        is_point.then_some(Self(key)).ok_or(KeyError::NotPublic)
    }

    pub fn as_der(&self) -> &[u8; Self::LEN] {
        &self.0
    }

    pub fn hash(&self) -> KeyHash {
        KeyHash(Sha256::digest(self.0).into())
    }

    /// Whether `signature`, in DER, is this key's over the SHA-256 of
    /// `message`.
    pub fn signed(&self, message: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &self.0[HEADER.len()..])
            .verify(message, signature)
            .is_ok()
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PublicKey")
    }
}

/// The SHA-256 of a [`PublicKey`]: what a pairing code says of the Mac's.
#[derive(Clone, Copy)]
pub struct KeyHash([u8; 32]);

impl KeyHash {
    pub fn new(hash: [u8; 32]) -> Self {
        Self(hash)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// In constant time.
impl PartialEq for KeyHash {
    fn eq(&self, other: &Self) -> bool {
        verify_slices_are_equal(&self.0, &other.0).is_ok()
    }
}

impl Eq for KeyHash {}

impl fmt::Debug for KeyHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyHash")
    }
}

/// A private key that signs without being handed over: the Secure Enclave's
/// on a phone, a file's in the tests.
pub trait Signs: Send + Sync + fmt::Debug {
    fn public_key(&self) -> PublicKey;
    /// An ECDSA P-256 signature over the SHA-256 of `message`, in DER.
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, SignError>;
}

/// A key that didn't sign: it's gone, or its phone is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the key didn't sign")]
pub struct SignError;

/// The Mac's private key.
#[derive(Clone)]
pub struct MacKey {
    pair: Arc<EcdsaKeyPair>,
    public: PublicKey,
}

impl MacKey {
    pub fn generate() -> Result<Self, KeyError> {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING)
            .map_err(|_unspecified| KeyError::NotMade)?;
        Self::of(pair)
    }

    pub fn from_pkcs8(der: &[u8]) -> Result<Self, KeyError> {
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, der)
            .map_err(|_rejected| KeyError::NotPrivate)?;
        Self::of(pair)
    }

    /// The key itself, for the one place that keeps it.
    pub fn to_pkcs8(&self) -> Result<Vec<u8>, KeyError> {
        let der = self.pair.to_pkcs8v1();
        let der = der.map_err(|_unspecified| KeyError::NotPrivate)?;
        Ok(der.as_ref().to_vec())
    }

    fn of(pair: EcdsaKeyPair) -> Result<Self, KeyError> {
        let der = [&HEADER, pair.public_key().as_ref()].concat();
        let public = PublicKey::from_der(&der)?;
        let pair = Arc::new(pair);
        Ok(Self { pair, public })
    }
}

impl Signs for MacKey {
    fn public_key(&self) -> PublicKey {
        self.public
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, SignError> {
        let signature = self.pair.sign(&SystemRandom::new(), message);
        let signature = signature.map_err(|_unspecified| SignError)?;
        Ok(signature.as_ref().to_vec())
    }
}

/// Never what it is.
impl fmt::Debug for MacKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MacKey")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::ECDSA_P384_SHA384_ASN1_SIGNING;

    #[test]
    fn a_key_reads_back_and_signs_as_itself() {
        let key = MacKey::generate().unwrap();
        let again = MacKey::from_pkcs8(&key.to_pkcs8().unwrap()).unwrap();
        let public = PublicKey::from_der(again.public_key().as_der()).unwrap();
        assert_eq!(public, key.public_key());
        assert!(public.signed(b"hello", &again.sign(b"hello").unwrap()));
    }

    #[test]
    fn refuses_a_signature_of_other_bytes_or_another_key() {
        let (key, other) = (MacKey::generate().unwrap(), MacKey::generate().unwrap());
        let signature = key.sign(b"hello").unwrap();
        assert!(!key.public_key().signed(b"hullo", &signature));
        assert!(!other.public_key().signed(b"hello", &signature));
        assert!(!key.public_key().signed(b"hello", b""));
        assert_ne!(key.public_key().hash(), other.public_key().hash());
    }

    #[test]
    fn refuses_what_is_no_public_key() {
        let good = *MacKey::generate().unwrap().public_key().as_der();
        let mut compressed = good;
        compressed[HEADER.len()] = 0x02;
        let mut other_curve = good;
        other_curve[22] ^= 1;
        let mut off_the_curve = good;
        off_the_curve[90] ^= 1;
        let longer = [&good[..], &[0]].concat();
        for (what, der) in [
            ("nothing", &[][..]),
            ("one byte less", &good[..90]),
            ("one byte more", &longer),
            ("a point alone", &good[HEADER.len()..]),
            ("a compressed point's mark", &compressed),
            ("another curve's name", &other_curve),
            ("a point off the curve", &off_the_curve),
        ] {
            assert_eq!(PublicKey::from_der(der), Err(KeyError::NotPublic), "{what}");
        }
    }

    #[test]
    fn refuses_what_is_no_private_key() {
        let p384 = EcdsaKeyPair::generate(&ECDSA_P384_SHA384_ASN1_SIGNING).unwrap();
        let p384 = p384.to_pkcs8v1().unwrap();
        for der in [b"".as_slice(), b"a key", p384.as_ref()] {
            let refused = MacKey::from_pkcs8(der).err();
            assert_eq!(refused, Some(KeyError::NotPrivate));
        }
    }

    #[test]
    fn says_nothing_of_a_key_in_a_log() {
        let key = MacKey::generate().unwrap();
        let shown = format!("{key:?} {:?} {:?}", key.public, key.public.hash());
        assert_eq!(shown, "MacKey PublicKey KeyHash");
    }
}
