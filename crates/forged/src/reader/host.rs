//! `forged reader`: what Chrome starts for Pixelbots's extension (native
//! messaging) and what joins it to forged's socket.
//!
//! Chrome sends a message on stdin and reads the answer on stdout, each as
//! its length in four bytes and then its JSON. Every message is read as a
//! [`ReaderNextParams`] and sent on as `reader.next`: the extension names no
//! method, so it reaches nothing else in forged. When Chrome or forged goes,
//! this ends, and the extension starts it again.

use anyhow::Context as _;
use forge_core::descriptors::unshared;
use forge_proto::{
    HelloParams, Incoming, PROTOCOL_VERSION, ReaderNext, ReaderNextParams, Request, RpcError,
    decode, encode, method,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

/// The longest message taken: a page's words, as JSON.
const MAX_MESSAGE: u32 = 4 * 1024 * 1024;

/// Join Chrome, on `from` and `to`, to the forged at `socket` until either
/// goes. What went wrong is the extension's last message: it shows it.
pub fn serve(socket: &Path, mut from: impl Read, mut to: impl Write) -> anyhow::Result<()> {
    let done = join(socket, &mut from, &mut to);
    if let Err(e) = &done {
        say(&mut to, &json!({ "error": format!("{e:#}") }))?;
    }
    done
}

fn join(socket: &Path, from: &mut impl Read, to: &mut impl Write) -> anyhow::Result<()> {
    let mut forged = Forged::connect(socket)?;
    while let Some(asked) = hear(from)? {
        let next: ReaderNext = serde_json::from_value(forged.call(method::READER_NEXT, asked)?)?;
        say(to, &next)?;
    }
    Ok(())
}

/// Chrome's next message, or nothing once it has gone.
fn hear(from: &mut impl Read) -> anyhow::Result<Option<ReaderNextParams>> {
    let mut length = [0; 4];
    match from.read_exact(&mut length) {
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        read => read?,
    }
    // Chrome writes it in the Mac's own byte order.
    let length = u32::from_ne_bytes(length);
    anyhow::ensure!(length <= MAX_MESSAGE, "the page is too long to pass on");
    let mut message = Vec::new();
    from.take(length.into()).read_to_end(&mut message)?;
    let asked = serde_json::from_slice(&message).context(
        "the Pixelbots extension is another version than Pixelbots; run `pixelbots chrome-extension \
             install` and reload the extension in Chrome",
    )?;
    Ok(Some(asked))
}

fn say(to: &mut impl Write, message: &impl Serialize) -> anyhow::Result<()> {
    let message = serde_json::to_vec(message)?;
    to.write_all(&u32::try_from(message.len())?.to_ne_bytes())?;
    to.write_all(&message)?;
    Ok(to.flush()?)
}

/// A connection to forged that asks one thing at a time.
struct Forged {
    read: BufReader<UnixStream>,
    write: UnixStream,
    asked: u64,
}

impl Forged {
    fn connect(socket: &Path) -> anyhow::Result<Self> {
        let write = unshared(|| UnixStream::connect(socket))
            .context("Pixelbots isn't running; run `pixelbots daemon start`")?;
        let mut forged = Self {
            read: BufReader::new(write.try_clone()?),
            write,
            asked: 0,
        };
        let hello = HelloParams {
            client: concat!("forged-reader ", env!("CARGO_PKG_VERSION")).into(),
            protocol: PROTOCOL_VERSION,
            session: None,
        };
        forged.call(method::HELLO, hello)?;
        Ok(forged)
    }

    fn call(&mut self, name: &str, params: impl Serialize) -> anyhow::Result<Value> {
        self.asked += 1;
        let line = encode(&Request::new(self.asked, name, params));
        self.write.write_all(line.as_bytes())?;
        let mut line = String::new();
        anyhow::ensure!(self.read.read_line(&mut line)? > 0, "Pixelbots stopped");
        match decode(&line).map_err(refused)? {
            Incoming::Response(reply) => match reply.error {
                Some(e) => Err(refused(e)),
                None => Ok(reply.result.unwrap_or_default()),
            },
            _ => anyhow::bail!("Pixelbots answered with something else"),
        }
    }
}

fn refused(e: RpcError) -> anyhow::Error {
    anyhow::anyhow!(e.message)
}
