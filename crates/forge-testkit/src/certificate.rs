//! A certificate for a server that isn't the relay asked for: X.509 as
//! Apple wants it, so that only what a test gets wrong is wrong with it.

use forge_phone::keys::{MacKey, Signs};
use jiff::{SignedDuration, Timestamp};
use std::net::Ipv4Addr;

/// A server's certificate, good for two days, that its own key signed.
#[derive(Debug)]
pub struct SelfSigned {
    pub der: Vec<u8>,
    /// Its private key.
    pub pkcs8: Vec<u8>,
}

impl SelfSigned {
    /// One for `host`: a name or an address.
    pub fn of(host: &str) -> Self {
        let key = MacKey::generate().expect("a key");
        Self {
            der: certificate(&key, host),
            pkcs8: key.to_pkcs8().expect("its key"),
        }
    }
}

fn certificate(key: &MacKey, host: &str) -> Vec<u8> {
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
    let host = match host.parse::<Ipv4Addr>() {
        Ok(address) => der(0x87, &[&address.octets()]),
        Err(_) => der(0x82, &[host.as_bytes()]),
    };
    let host = extension(b"\x55\x1d\x11", &host);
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
            &der(0xa3, &[&der(SEQUENCE, &[&host, &server])]),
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
