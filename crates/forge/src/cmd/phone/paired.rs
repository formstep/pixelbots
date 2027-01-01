//! `forge phone list`, `forge phone remove <number>` and `forge phone answers
//! on|off`: the paired phones, how this Mac stands with their relay, what
//! they may answer and what a removal still has to do (docs/spec-relay.md
//! §4.6, §5.9).
//!
//! A phone's name is its own claim, and why something failed may quote what
//! the relay said: both are cleaned.

use super::Switch;
use forge::Client;
use forge::columns::{fitted, wide};
use forge::text::one_line;
use forge::when::{day, near, now_ms};
use forge_proto::{
    PhoneConnection, PhoneFailed, PhoneInfo, PhoneRemoveParams, PhoneRemoved, PhoneSetParams,
    PhoneStatus, PhoneUnfinished, method,
};

pub async fn list(client: &Client) -> anyhow::Result<()> {
    let status = client.call(method::PHONE_STATUS, ()).await?;
    print!("{}", listed(&status, now_ms()));
    Ok(())
}

pub async fn remove(client: &Client, number: u32) -> anyhow::Result<()> {
    let params = PhoneRemoveParams { number };
    let gone = client.call(method::PHONE_REMOVE, params).await?;
    print!("{}", removed(number, &gone));
    Ok(())
}

pub async fn answers(client: &Client, switch: Switch) -> anyhow::Result<()> {
    let params = PhoneSetParams {
        signed_answers: switch == Switch::On,
    };
    let () = client.call(method::PHONE_SET, params).await?;
    print!("{}", switched(switch));
    Ok(())
}

/// The asks that a phone answers after Face ID.
const SIGNED: &str = "permission, budget, run start and gate asks";

fn switched(switch: Switch) -> String {
    match switch {
        Switch::On => format!("Phones may answer {SIGNED}, after Face ID.\n"),
        Switch::Off => format!(
            "Phones can't answer {SIGNED}.\nThey can still answer mentions and questions.\n"
        ),
    }
}

/// The relay and what the phones may answer, then the phones, then what you
/// should know, each apart.
fn listed(status: &PhoneStatus, now_ms: i64) -> String {
    let relay = status.relay.as_deref().map(|relay| {
        let relay = one_line(relay);
        let may = if status.signed_answers {
            "on · phones may answer"
        } else {
            "off · phones can't answer"
        };
        format!(
            "relay    {relay} · {}\nanswers  {may} {SIGNED}\n",
            stands(&status.connection, now_ms)
        )
    });
    let another_mac = status.another_mac_ms.map(|at| another_mac(at, now_ms));
    let parts = [
        relay,
        Some(phones(&status.phones, now_ms)),
        another_mac,
        failing(&status.failed, now_ms),
        left(&status.unfinished),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

fn stands(connection: &PhoneConnection, now_ms: i64) -> String {
    match connection {
        // Why, the line about the phones says.
        PhoneConnection::Off => "not connected".into(),
        PhoneConnection::Connecting => "connecting".into(),
        PhoneConnection::Connected { .. } => "connected".into(),
        PhoneConnection::Away { since_ms, why } => {
            format!(
                "not connected since {}\n         {}",
                near(*since_ms, now_ms),
                one_line(why)
            )
        }
    }
}

fn phones(phones: &[PhoneInfo], now_ms: i64) -> String {
    if phones.is_empty() {
        return "No phone is paired. Pair one with pixelbots phone pair.\n".into();
    }
    let rows: Vec<[String; 3]> = phones.iter().map(|phone| row(phone, now_ms)).collect();
    let widest = |column: usize| rows.iter().map(|row| wide(&row[column])).max();
    let (name, paired) = (widest(1).unwrap_or(0), widest(2).unwrap_or(0));
    let lines = rows.iter().zip(phones).map(|(row, phone)| {
        format!(
            "{:>3}  {}   {}   {}\n",
            row[0],
            fitted(&row[1], name),
            fitted(&row[2], paired),
            seen(phone, now_ms)
        )
    });
    lines.collect()
}

/// A phone's number, its name and when it was paired.
fn row(phone: &PhoneInfo, now_ms: i64) -> [String; 3] {
    [
        phone.number.to_string(),
        one_line(&phone.name),
        format!("paired {}", day(phone.paired_ms, now_ms)),
    ]
}

fn seen(phone: &PhoneInfo, now_ms: i64) -> String {
    match phone.seen_ms {
        _ if phone.is_here => "here now".into(),
        Some(at) => format!("seen {}", near(at, now_ms)),
        None => "not connected yet".into(),
    }
}

fn another_mac(at_ms: i64, now_ms: i64) -> String {
    format!(
        "Another Mac uses this Mac's place at the relay, last seen {}.\n\
         If it isn't yours, remove every phone and pair again: that gives a new place.\n",
        near(at_ms, now_ms)
    )
}

/// The phones as which connecting fails often, and once what that can be.
fn failing(failed: &[PhoneFailed], now_ms: i64) -> Option<String> {
    let rows = failed.iter().map(|its| {
        format!(
            "Connecting as phone {} failed {} times in 24 hours, last tried {}.\n",
            its.number,
            its.times,
            near(its.last_ms, now_ms)
        )
    });
    let rows: String = rows.collect();
    (!rows.is_empty()).then(|| {
        rows + "This can be the phone's own network, or someone else, who can't get in without\n\
                the phone's key. If it goes on where the network is good, remove the phone and\n\
                pair it again: that closes the old way in.\n"
    })
}

fn removed(number: u32, gone: &PhoneRemoved) -> String {
    let said = format!("Removed phone {number} ({}).\n", one_line(&gone.name));
    said + &left(&gone.unfinished).unwrap_or_default()
}

/// What removals still have to do, each apart.
fn left(unfinished: &[PhoneUnfinished]) -> Option<String> {
    let parts = unfinished.iter().map(|what| match what {
        PhoneUnfinished::File { number, why } => format!(
            "Phone {number} is shut out, but not removed yet:\n  {}\n\
             Pixelbots tries again every second. If forged restarts before that works, the\n\
             phone is let in again: remove it again then.\n",
            one_line(why)
        ),
        PhoneUnfinished::Relay { number } => format!(
            "Phone {number} is shut out, but the relay hasn't heard yet that it's gone.\n\
             Pixelbots tells it as soon as it can.\n"
        ),
        PhoneUnfinished::Keys => "This Mac's keys for its phones aren't deleted yet. No phone \
                                  needs them.\nPixelbots tries again every minute.\n"
            .into(),
    });
    let parts: Vec<String> = parts.collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

#[cfg(test)]
mod tests;
