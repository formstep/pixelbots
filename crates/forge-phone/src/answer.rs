//! The bytes a phone signs when it answers an ask (docs/spec-relay.md §6.2),
//! built by both ends with this code. Which asks a phone may answer, and
//! whether one still waits, is forged's.

use crate::keys::KeyHash;
use crate::relay::Hex;

/// What a phone may answer to an ask it signs for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Once,
    Deny,
}

/// One answer, with everything its signature ties it to.
#[derive(Debug, Clone, Copy)]
pub struct Answered<'a> {
    /// The Mac it's for.
    pub mac: &'a KeyHash,
    pub factory: &'a str,
    pub approval: u64,
    pub answer: Answer,
    /// The hash of the ask as it was sent, which forged worked out.
    pub shown: &'a Hex<32>,
    pub request: RequestId,
}

/// A factory's id that's longer than two bytes can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a factory's id has at most 65535 bytes")]
pub struct FactoryTooLong;

impl Answered<'_> {
    /// The bytes the phone's answer key signs.
    pub fn message(&self) -> Result<Vec<u8>, FactoryTooLong> {
        let length = u16::try_from(self.factory.len()).map_err(|_too_big| FactoryTooLong)?;
        let answer = match self.answer {
            Answer::Once => 1,
            Answer::Deny => 0,
        };
        Ok([
            b"forge-phone answer v1\0".as_slice(),
            self.mac.as_bytes(),
            &length.to_be_bytes(),
            self.factory.as_bytes(),
            &self.approval.to_be_bytes(),
            &[answer],
            &self.shown.0,
            &self.request.0,
        ]
        .concat())
    }
}

/// The UUID of a write, which a phone gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestId([u8; 16]);

impl RequestId {
    pub fn new(uuid: [u8; 16]) -> Self {
        Self(uuid)
    }

    /// A UUID as it's usually written, in small or capital letters.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('-');
        for length in [8, 4, 4, 4, 12] {
            if parts.next()?.len() != length {
                return None;
            }
        }
        if parts.next().is_some() {
            return None;
        }
        let digits = text.replace('-', "").to_ascii_lowercase();
        Hex::parse(&digits).map(|Hex(uuid)| Self(uuid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77";

    #[test]
    fn each_part_of_an_answer_is_in_the_bytes() {
        let (mac, other_mac) = (KeyHash::new([1; 32]), KeyHash::new([2; 32]));
        let (shown, other_shown) = (Hex([3; 32]), Hex([4; 32]));
        let this = Answered {
            mac: &mac,
            factory: "acme",
            approval: 812,
            answer: Answer::Once,
            shown: &shown,
            request: RequestId::parse(UUID).unwrap(),
        };
        let bytes = this.message().unwrap();
        let others = [
            Answered {
                mac: &other_mac,
                ..this
            },
            Answered {
                factory: "acmf",
                ..this
            },
            Answered {
                approval: 813,
                ..this
            },
            Answered {
                answer: Answer::Deny,
                ..this
            },
            Answered {
                shown: &other_shown,
                ..this
            },
            Answered {
                request: RequestId([0; 16]),
                ..this
            },
        ];
        for other in others {
            assert_ne!(other.message().unwrap(), bytes, "{other:?}");
        }
    }

    #[test]
    fn refuses_a_factorys_id_whose_length_does_not_fit() {
        let (mac, shown) = (KeyHash::new([1; 32]), Hex([3; 32]));
        let long = "a".repeat(65_536);
        let answered = |factory| Answered {
            mac: &mac,
            factory,
            approval: 1,
            answer: Answer::Deny,
            shown: &shown,
            request: RequestId([0; 16]),
        };
        assert_eq!(answered(&long).message(), Err(FactoryTooLong));
        answered(&long[1..]).message().unwrap();
    }

    #[test]
    fn refuses_a_request_id_that_is_no_uuid() {
        let capitals = RequestId::parse(&UUID.to_uppercase());
        assert_eq!(capitals, RequestId::parse(UUID));
        assert!(capitals.is_some());
        for text in [
            "",
            "0193e0c27d4b7a109c3e5b1f0a6d2e77",
            "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e7",
            "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e7g",
            "0193e0c27-d4b-7a10-9c3e-5b1f0a6d2e77",
            "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77-",
            "{0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77}",
        ] {
            assert_eq!(RequestId::parse(text), None, "{text}");
        }
    }
}
