//! A paired phone in the terminal, for trying Forge without an iPhone
//! (docs/spec-relay.md §11.2): `forge_testkit::fake_phone` with its keys in
//! `$FORGE_HOME/fake-phone`.

use forge_phone::answer::Answer;
use forge_phone::pairing::PairingCode;
use forge_testkit::fake_phone::{Asking, FakePhone, request_id};
use serde_json::{Value, json};
use std::error::Error;
use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use tokio::time::timeout;

const USAGE: &str = "\
usage: forge-fake-phone pair <code>              ask to be paired
       forge-fake-phone call <method> [params]   print what a method answers
       forge-fake-phone post <channel> <text>    write, and print the reply as it streams
       forge-fake-phone answer <id> once|deny    answer an ask, signed if it has to be
       forge-fake-phone listen <params>          subscribe, and print each event

A write called by `call` needs a `request_id` in its params; `post` and `answer`
make one.";

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("forge-fake-phone: {why}");
            ExitCode::FAILURE
        }
    }
}

async fn run(words: &[&str]) -> Result<(), Box<dyn Error>> {
    match words {
        ["pair", code] => pair(code.parse()?).await,
        ["call", method] => call(method, json!({})).await,
        ["call", method, params] => call(method, serde_json::from_str(params)?).await,
        ["post", channel, text] => post(channel, text).await,
        ["answer", id, "once"] => answer(id.parse()?, Answer::Once).await,
        ["answer", id, "deny"] => answer(id.parse()?, Answer::Deny).await,
        ["listen", params] => listen(serde_json::from_str(params)?).await,
        _ => Err(USAGE.into()),
    }
}

async fn pair(code: PairingCode) -> Result<(), Box<dyn Error>> {
    let folder = folder()?;
    let asking = Asking::start(code, "Fake phone").await?;
    let (first, last) = asking.digits.split_at(3);
    println!("This phone shows {first} {last}. Confirm it on the Mac.");
    let phone = asking.wait().await?;
    phone.save(&folder)?;
    phone.connect().await?.close().await;
    println!("Paired as phone {}.", phone.number);
    Ok(())
}

async fn call(method: &str, params: Value) -> Result<(), Box<dyn Error>> {
    let mut mac = FakePhone::load(&folder()?)?.connect().await?;
    let answer = mac.call(method, params).await;
    mac.close().await;
    println!("{:#}", answer?);
    Ok(())
}

/// What it signs is what the Mac says of the ask now, unseen: a phone shows
/// it first.
async fn answer(id: u64, answer: Answer) -> Result<(), Box<dyn Error>> {
    let phone = FakePhone::load(&folder()?)?;
    let mut mac = phone.connect().await?;
    let factories = mac.call("factory.list", json!({})).await?;
    let factory = match factories.as_array().map(Vec::as_slice) {
        Some([only]) => only["id"].as_str().ok_or("a factory without an id")?,
        _ => return Err("it answers only where one factory is registered".into()),
    };
    let of_it = json!({ "factory": factory, "id": id });
    let ask = mac.call("approval.get", of_it).await?;
    let params = phone.answers(factory, &ask, answer)?;
    let answered = mac.call("approval.resolve", params).await;
    mac.close().await;
    println!("{:#}", answered?);
    Ok(())
}

/// Forge joins what a bot writes and may send the last of it after its run
/// ended, a quarter of a second at most.
const LATE: Duration = Duration::from_secs(1);

async fn post(channel: &str, text: &str) -> Result<(), Box<dyn Error>> {
    let mut mac = FakePhone::load(&folder()?)?.connect().await?;
    // Before the message, so that nothing of the reply is missed.
    mac.call("session.subscribe", json!({ "deltas": true }))
        .await?;
    let params = json!({ "channel": channel, "text": text, "request_id": request_id() });
    let posted = mac.call("channel.post", params).await?;
    if let Some(note) = posted["note"].as_str() {
        println!("{note}");
    }
    let runs = posted["runs"].as_array().into_iter().flatten();
    let runs: Vec<u64> = runs.filter_map(|run| run["number"].as_u64()).collect();
    let mut ended = Vec::new();
    while ended.len() < runs.len() {
        let event = mac.next_event().await?;
        print_piece(&event, &runs)?;
        ended.extend(end(&event).filter(|(run, _)| runs.contains(run)));
    }
    let late = async {
        loop {
            print_piece(&mac.next_event().await?, &runs)?;
        }
    };
    let late: Result<Result<(), Box<dyn Error>>, _> = timeout(LATE, late).await;
    late.unwrap_or(Ok(()))?;
    for (run, how) in ended {
        println!("\nrun #{run} {how}");
    }
    mac.close().await;
    Ok(())
}

/// The run that `event` says has ended, and how.
fn end(event: &Value) -> Option<(u64, String)> {
    let said = &event["params"];
    let how = said["kind"].as_str()?.strip_prefix("run.")?;
    let is_end = matches!(how, "completed" | "failed" | "cancelled");
    let run = said["data"]["run"].as_u64()?;
    is_end.then(|| (run, how.to_string()))
}

/// Print what `event` has of what one of `runs` writes, if it has any.
fn print_piece(event: &Value, runs: &[u64]) -> io::Result<()> {
    let piece = &event["params"];
    let is_ours = piece["run"].as_u64().is_some_and(|run| runs.contains(&run));
    if event["method"] == "run.delta" && is_ours {
        let mut out = io::stdout();
        out.write_all(piece["text"].as_str().unwrap_or_default().as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

async fn listen(params: Value) -> Result<(), Box<dyn Error>> {
    let mut mac = FakePhone::load(&folder()?)?.connect().await?;
    mac.call("session.subscribe", params).await?;
    loop {
        println!("{}", mac.next_event().await?);
    }
}

/// Never the Forge you use every day: its folder has to be named.
fn folder() -> Result<PathBuf, Box<dyn Error>> {
    let home = std::env::var_os("FORGE_HOME").filter(|home| !home.is_empty());
    let home =
        home.ok_or("set FORGE_HOME to a folder for trying Forge; its keys are kept there")?;
    Ok(PathBuf::from(home).join("fake-phone"))
}
