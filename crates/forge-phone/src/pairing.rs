//! The pairing code's text, the door it opens, and the six digits both ends
//! show (docs/spec-relay.md §4.4, §4.5). When a pairing begins, how long it
//! waits and who confirms it is forged's.

use crate::keys::{KeyHash, PublicKey};
use crate::relay::{AddressError, Hex, Id, RelayAddress, named};
use aws_lc_rs::constant_time::verify_slices_are_equal;
use aws_lc_rs::rand;
use sha2::{Digest, Sha256};
use std::fmt;
use std::str::FromStr;

/// The code's text before its format.
const NAME: &str = "FORGE";
/// The one format there is.
const FORMAT: &str = "1";
/// RFC 4648's base32: five bits a character.
const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
/// The bytes before the relay's address: place, key's hash, secret, length.
const FIXED: usize = 65;

/// The 16 random bytes that let a phone ask to be paired, once.
#[derive(Clone, Copy)]
pub struct PairingSecret([u8; 16]);

impl PairingSecret {
    pub fn new(secret: [u8; 16]) -> Self {
        Self(secret)
    }

    /// A new one, from the system's randomness.
    pub fn generate() -> Result<Self, NoRandomness> {
        let mut secret = [0; 16];
        rand::fill(&mut secret).map_err(|_unspecified| NoRandomness)?;
        Ok(Self(secret))
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// As it goes in a hello.
    pub fn to_hex(&self) -> Hex<16> {
        Hex(self.0)
    }

    /// The door a phone comes in by to be paired. The relay hears of it and
    /// can't tell the secret from it.
    pub fn door(&self) -> Id {
        named("forge-phone pairing door v1", &self.0)
    }
}

/// In constant time.
impl PartialEq for PairingSecret {
    fn eq(&self, other: &Self) -> bool {
        verify_slices_are_equal(&self.0, &other.0).is_ok()
    }
}

impl Eq for PairingSecret {}

/// Never what it is.
impl fmt::Debug for PairingSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingSecret")
    }
}

/// The system gave no random bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the system gave no random bytes")]
pub struct NoRandomness;

/// What the QR code on the Mac's screen says. Its text is what [`Display`]
/// writes and [`FromStr`] reads.
///
/// [`Display`]: fmt::Display
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingCode {
    pub place: Id,
    /// The hash of the key the Mac proves it has.
    pub mac: KeyHash,
    pub secret: PairingSecret,
    pub relay: RelayAddress,
}

/// Why a text is no pairing code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CodeError {
    #[error("this isn't a pairing code of Forge; one starts with FORGE1:")]
    Prefix,
    #[error("this pairing code is of another version; update the app and Forge on the Mac")]
    Format,
    #[error("a pairing code has only the letters A to Z and the digits 2 to 7, not {0:?}")]
    Character(char),
    #[error("this pairing code is too short; a part of it is missing")]
    Short,
    #[error("this pairing code doesn't end where it says; it was cut or has more after it")]
    Length,
    #[error("the relay's address in this pairing code can't be read: {0}")]
    Address(#[from] AddressError),
}

impl fmt::Display for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let address = self.relay.as_str().as_bytes();
        let length = u8::try_from(address.len()).expect("an address has at most 100 bytes");
        let bytes = [
            &self.place.0[..],
            self.mac.as_bytes(),
            self.secret.as_bytes(),
            &[length],
            address,
        ]
        .concat();
        write!(f, "{NAME}{FORMAT}:{}", base32(&bytes))
    }
}

impl FromStr for PairingCode {
    type Err = CodeError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (format, code) = text
            .strip_prefix(NAME)
            .and_then(|rest| rest.split_once(':'))
            .ok_or(CodeError::Prefix)?;
        if format != FORMAT {
            let is_format = !format.is_empty() && format.bytes().all(|c| c.is_ascii_digit());
            return Err(if is_format {
                CodeError::Format
            } else {
                CodeError::Prefix
            });
        }
        let (bytes, is_whole) = from_base32(code)?;
        if bytes.len() < FIXED + RelayAddress::MIN {
            return Err(CodeError::Short);
        }
        let (fixed, address) = bytes.split_at(FIXED);
        let length = usize::from(fixed[64]);
        if !(RelayAddress::MIN..=RelayAddress::MAX).contains(&length) {
            return Err(AddressError::Length.into());
        }
        if address.len() != length || !is_whole {
            return Err(CodeError::Length);
        }
        let address = str::from_utf8(address).map_err(|_not_ascii| AddressError::Character)?;
        Ok(Self {
            place: Hex(array(&fixed[..16])),
            mac: KeyHash::new(array(&fixed[16..48])),
            secret: PairingSecret(array(&fixed[48..64])),
            relay: address.parse()?,
        })
    }
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    bytes
        .try_into()
        .expect("the ranges are as long as the types")
}

fn base32(bytes: &[u8]) -> String {
    let mut text = String::new();
    for five in bytes.chunks(5) {
        let mut group = [0; 8];
        group[3..3 + five.len()].copy_from_slice(five);
        let group = u64::from_be_bytes(group);
        // As many characters as its bits need.
        for at in 0..(five.len() * 8).div_ceil(5) {
            let five_bits = group >> (35 - 5 * at) & 31;
            text.push(char::from(
                ALPHABET[usize::try_from(five_bits).expect("5 bits")],
            ));
        }
    }
    text
}

/// The bytes `text` stands for, and whether it's how they're written: with no
/// character and no bit left over.
fn from_base32(text: &str) -> Result<(Vec<u8>, bool), CodeError> {
    let mut bytes = Vec::new();
    let (mut kept, mut bits) = (0_u16, 0);
    for c in text.chars() {
        let value = ALPHABET.iter().position(|a| char::from(*a) == c);
        let value = value.ok_or(CodeError::Character(c))?;
        kept = kept << 5 | u16::try_from(value).expect("5 bits");
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push(u8::try_from(kept >> bits).expect("8 bits"));
            kept &= (1 << bits) - 1;
        }
    }
    Ok((bytes, bits < 5 && kept == 0))
}

/// The six digits both ends show before a phone is paired: they tie the keys
/// the Mac is about to keep to the phone in your hand. `answer` is the
/// phone's answer key, if it has one.
pub fn digits(
    mac: &PublicKey,
    connection: &PublicKey,
    answer: Option<&PublicKey>,
    secret: &PairingSecret,
) -> String {
    let mut hash = Sha256::new()
        .chain_update("forge-phone pairing digits v1\0")
        .chain_update(mac.as_der())
        .chain_update(connection.as_der());
    if let Some(answer) = answer {
        hash.update(answer.as_der());
    }
    let hash = hash.chain_update(secret.as_bytes()).finalize();
    let first = u32::from_be_bytes(array(&hash[..4]));
    format!("{:06}", first % 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_testkit::random;

    const ADDRESS: &str = "relay.example";

    fn code() -> PairingCode {
        PairingCode {
            place: Hex([1; 16]),
            mac: KeyHash::new([2; 32]),
            secret: PairingSecret([3; 16]),
            relay: ADDRESS.parse().unwrap(),
        }
    }

    /// A code whose bytes a test has changed.
    fn changed(change: impl FnOnce(&mut Vec<u8>)) -> Result<PairingCode, CodeError> {
        let text = code().to_string();
        let (mut bytes, _) = from_base32(text.strip_prefix("FORGE1:").unwrap()).unwrap();
        change(&mut bytes);
        format!("FORGE1:{}", base32(&bytes)).parse()
    }

    /// One whose address is another.
    fn with_address(address: &[u8]) -> Result<PairingCode, CodeError> {
        changed(|bytes| {
            bytes.truncate(64);
            bytes.push(u8::try_from(address.len()).unwrap());
            bytes.extend(address);
        })
    }

    #[test]
    fn a_code_reads_back() {
        for length in 4..=100 {
            let relay = "a".repeat(length).parse().unwrap();
            let code = PairingCode { relay, ..code() };
            assert_eq!(code.to_string().parse(), Ok(code));
        }
    }

    #[test]
    fn its_size_is_what_the_screens_were_drawn_for() {
        let relay = "a".repeat(40).parse().unwrap();
        let text = PairingCode { relay, ..code() }.to_string();
        assert_eq!(text.len(), 175);
    }

    #[test]
    fn refuses_another_prefix() {
        let text = code().to_string();
        let rest = text.strip_prefix("FORGE1:").unwrap();
        for prefix in [
            "", "FORGE", "FORGE1", "FORGE:", "forge1:", " FORGE1:", "FORGEX:",
        ] {
            let refused = format!("{prefix}{rest}").parse::<PairingCode>();
            assert_eq!(refused, Err(CodeError::Prefix), "{prefix:?}");
        }
    }

    #[test]
    fn says_to_update_for_another_format() {
        for text in ["FORGE2:ABC", "FORGE10:", "FORGE01:ABC"] {
            assert_eq!(text.parse::<PairingCode>(), Err(CodeError::Format));
        }
    }

    #[test]
    fn refuses_a_character_outside_the_alphabet() {
        for c in ['a', '0', '1', '8', '=', ' ', '\n', 'Ä'] {
            let refused = format!("{}{c}", code()).parse::<PairingCode>();
            assert_eq!(refused, Err(CodeError::Character(c)));
        }
    }

    #[test]
    fn refuses_fewer_bytes_than_69() {
        let short = changed(|bytes| {
            bytes.truncate(68);
            bytes[64] = 4;
        });
        assert_eq!(short, Err(CodeError::Short));
        assert_eq!("FORGE1:".parse::<PairingCode>(), Err(CodeError::Short));
        assert_eq!(with_address(b"a.bc").unwrap().relay.as_str(), "a.bc");
    }

    #[test]
    fn refuses_a_length_that_is_not_its_own() {
        assert_eq!(changed(|b| b.push(b'x')), Err(CodeError::Length));
        assert_eq!(changed(|b| b.truncate(70)), Err(CodeError::Length));
        // A character more than its bytes need, and a bit set that's none's.
        let text = code().to_string();
        let refused = format!("{text}A").parse::<PairingCode>();
        assert_eq!(refused, Err(CodeError::Length));
        let refused = format!("{}B", &text[..text.len() - 1]).parse::<PairingCode>();
        assert_eq!(refused, Err(CodeError::Length));
    }

    #[test]
    fn refuses_an_address_too_short_or_too_long() {
        for n in [0, 3, 101, 255] {
            let refused = changed(|bytes| {
                bytes.resize(FIXED + 200, b'a');
                bytes[64] = n;
            });
            assert_eq!(refused, Err(AddressError::Length.into()), "{n}");
        }
        with_address(&[b'a'; 100]).unwrap();
    }

    #[test]
    fn refuses_an_address_with_anything_else_in_it() {
        for address in [
            "Relay.example",
            "relay example",
            "relay/v1",
            "a@relay",
            "relay?x",
            "rel\u{e4}y",
            "relay\n",
        ] {
            let refused = with_address(address.as_bytes());
            assert_eq!(refused, Err(AddressError::Character.into()), "{address:?}");
        }
        let refused = with_address(&[0xff; 4]);
        assert_eq!(refused, Err(AddressError::Character.into()));
    }

    #[test]
    fn refuses_an_address_that_is_no_host_with_a_port() {
        for address in [
            ":443",
            "relay:",
            "relay:0",
            "relay:65536",
            "relay:x",
            "a:1:2",
            "relay:443",
            "relay:0443",
            "relay:08787",
        ] {
            let refused = with_address(address.as_bytes());
            assert_eq!(refused, Err(AddressError::Port.into()), "{address:?}");
        }
        let code = with_address(b"localhost:8787").unwrap();
        assert_eq!((code.relay.host(), code.relay.port()), ("localhost", 8787));
    }

    /// Whatever is pasted: it's refused, or it's a code as Forge writes it.
    #[test]
    fn no_text_panics_and_what_reads_is_how_it_is_written() {
        let mut number = random::numbers(205);
        let good = code().to_string();
        let mut read = 0;
        for _ in 0..20_000 {
            let mut text: Vec<char> = good.chars().collect();
            for _ in 0..number(4) {
                let at = number(text.len());
                match number(3) {
                    0 => drop(text.remove(at)),
                    1 => text.insert(at, char::from(ALPHABET[number(32)])),
                    _ => text[at] = char::from(u8::try_from(number(128)).unwrap()),
                }
            }
            let text: String = text.into_iter().collect();
            if let Ok(code) = text.parse::<PairingCode>() {
                assert_eq!(code.to_string(), text);
                read += 1;
            }
        }
        assert!(read > 0, "none was read");
    }

    #[test]
    fn says_nothing_of_the_secret_in_a_log() {
        let shown = format!("{:?}", code());
        assert!(shown.contains("secret: PairingSecret,"), "{shown}");
        assert_ne!(PairingSecret([1; 16]), PairingSecret([2; 16]));
    }
}
