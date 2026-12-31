//! Human CLI controls for the factory-wide pause, not routine switches.

use forge::Client;
use forge_proto::{WorkParams, WorkState, method};

pub async fn pause(client: &Client, factory: Option<String>) -> anyhow::Result<()> {
    let _: WorkState = client
        .call(method::FACTORY_PAUSE, WorkParams { factory })
        .await?;
    println!("Everything is paused. Bots answer when you resume.");
    Ok(())
}

pub async fn resume(client: &Client, factory: Option<String>) -> anyhow::Result<()> {
    let _: WorkState = client
        .call(method::FACTORY_RESUME, WorkParams { factory })
        .await?;
    println!("Work can go on.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use serde_json::json;

    #[tokio::test]
    async fn shell_commands_use_the_factory_switch_not_the_routines_pause() {
        let (client, daemon) = fake_forged::start(|req| {
            let paused_at_ms = (req.method == method::FACTORY_PAUSE).then_some(123);
            fake_forged::ok(req, WorkState { paused_at_ms })
        })
        .await;
        pause(&client, Some("shop".into())).await.unwrap();
        resume(&client, Some("shop".into())).await.unwrap();
        drop(client);
        let calls = daemon.calls().await;
        assert_eq!(calls[1].method, method::FACTORY_PAUSE);
        assert_eq!(calls[2].method, method::FACTORY_RESUME);
        assert_eq!(calls[1].params, json!({"factory":"shop"}));
        assert_eq!(calls[2].params, calls[1].params);
    }
}
