//! A paired phone in the terminal, for trying Forge without an iPhone
//! (docs/spec-relay.md §11.2): `forge_testkit::fake_phone` with its keys in
//! `$FORGE_HOME/fake-phone`.

use forge_phone::pairing::PairingCode;
use forge_testkit::fake_phone::{Asking, FakePhone};
use serde_json::{Value, json};
use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
usage: forge-fake-phone pair <code>              ask to be paired
       forge-fake-phone call <method> [params]   print what a method answers
       forge-fake-phone listen <params>          subscribe, and print each event";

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
