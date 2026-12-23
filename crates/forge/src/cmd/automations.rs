//! `forge automation`: what starts bots without you typing (spec §9.1),
//! switching it on and off on this Mac, and the kill switch.

use clap::Subcommand;
use forge::Client;
use forge::automations::{
    came_of, near, none_start, starts, switch, switched_off, switched_on, times,
};
use forge::text::clean;
use forge_proto::{
    AutomationAction, AutomationFire, AutomationHistoryParams, AutomationInfo, AutomationList,
    AutomationParams, AutomationStarted, AutomationsPaused, FactoryParams, method,
};

#[derive(Subcommand)]
pub enum AutomationCommand {
    /// The automations in `automations/`, and how each is on this Mac.
    List,
    /// One automation: when it starts its bot, what holds it back, and what
    /// last happened to it.
    Show { name: String },
    /// Let one start its bot on this Mac again.
    On { name: String },
    /// Stop one from starting its bot on this Mac.
    Off { name: String },
    /// Start one's bot now, whatever it waits for.
    Run { name: String },
    /// Pause every automation until `resume-all`.
    PauseAll,
    /// Let them start again; what they missed meanwhile starts nothing.
    ResumeAll,
}

pub async fn automation(
    client: &Client,
    factory: Option<String>,
    command: AutomationCommand,
) -> anyhow::Result<()> {
    let params = |name| AutomationParams {
        factory: factory.clone(),
        name,
    };
    match command {
        AutomationCommand::List => list(client, factory).await?,
        AutomationCommand::Show { name } => show(client, factory, name).await?,
        AutomationCommand::On { name } => {
            let now: AutomationInfo = client.call(method::AUTOMATION_ENABLE, params(name)).await?;
            println!("{}", switched_on(&now));
        }
        AutomationCommand::Off { name } => {
            let now: AutomationInfo = client
                .call(method::AUTOMATION_DISABLE, params(name))
                .await?;
            println!("{}", switched_off(&now));
        }
        AutomationCommand::Run { name } => {
            let run: AutomationStarted = client
                .call(method::AUTOMATION_RUN_NOW, params(name))
                .await?;
            println!("{}", forge::automations::started(&run));
        }
        AutomationCommand::PauseAll => {
            let paused: AutomationsPaused = client
                .call(method::AUTOMATION_PAUSE_ALL, FactoryParams { factory })
                .await?;
            println!("{}", forge::automations::paused(&paused));
        }
        AutomationCommand::ResumeAll => {
            let () = client
                .call(method::AUTOMATION_RESUME_ALL, FactoryParams { factory })
                .await?;
            println!("{}", forge::automations::RESUMED);
        }
    }
    Ok(())
}

async fn list(client: &Client, factory: Option<String>) -> anyhow::Result<()> {
    let list: AutomationList = client
        .call(method::AUTOMATION_LIST, FactoryParams { factory })
        .await?;
    if list.automations.is_empty() {
        println!("No automations: each is a file in automations/.");
        return Ok(());
    }
    let now = jiff::Timestamp::now().as_millisecond();
    for a in &list.automations {
        println!("{}", line(a, now));
    }
    if let Some(why) = none_start(&list) {
        println!("None starts anything here: {}.", clean(&why));
    }
    Ok(())
}

async fn show(client: &Client, factory: Option<String>, name: String) -> anyhow::Result<()> {
    let params = AutomationParams {
        factory: factory.clone(),
        name: name.clone(),
    };
    let a: AutomationInfo = client.call(method::AUTOMATION_GET, params).await?;
    let params = AutomationHistoryParams {
        factory,
        name,
        limit: 10,
    };
    let fires: Vec<AutomationFire> = client.call(method::AUTOMATION_HISTORY, params).await?;
    let now = jiff::Timestamp::now().as_millisecond();
    for line in shown(&a, &fires, now) {
        println!("{line}");
    }
    Ok(())
}

/// One automation as `forge automation show` prints it: how it is here,
/// when it starts what, what holds it back, then what last happened to it.
fn shown(a: &AutomationInfo, fires: &[AutomationFire], now_ms: i64) -> Vec<String> {
    let mut lines = vec![
        format!("{} · {}", clean(&a.name), switch(a)),
        format!("  when    {}", clean(&a.when)),
    ];
    if let Some(project) = &a.project {
        lines.push(format!("  project {}", clean(project)));
    }
    match &a.action {
        AutomationAction::Bot { bot } => {
            lines.push(format!("  bot     {}", clean(bot)));
            if let Some(channel) = &a.channel {
                lines.push(format!("  in      #{}", clean(channel)));
            }
            lines.push(format!(
                "  does    {}",
                clean(&a.instruction).replace('\n', "\n          ")
            ));
        }
        AutomationAction::Workflow { workflow } => {
            lines.push(format!("  starts  workflow {}", clean(workflow)));
        }
    }
    let guards: Vec<String> = a.guards.iter().map(|guard| clean(guard)).collect();
    lines.push(format!("  guards  {}", guards.join("\n          ")));
    lines.extend(fires.iter().map(|fire| {
        format!(
            "  {:<15} {}",
            near(fire.fired_at_ms, now_ms),
            clean(&came_of(fire))
        )
    }));
    lines
}

/// `review-on-commit  on   reviewer  on a commit to main · last 11:17`
fn line(a: &AutomationInfo, now_ms: i64) -> String {
    let times = times(a, now_ms);
    let times = if times.is_empty() {
        times
    } else {
        format!(" · {times}")
    };
    format!(
        "{:<24} {:<18} {:<16} {}{times}",
        clean(&a.name),
        switch(a),
        starts(a),
        clean(&a.when)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{AutomationSwitch, FireOutcome, TriggerKind};

    /// `word` with an escape sequence that clears the screen in it.
    fn odd(word: &str) -> String {
        format!("{word}\u{1b}[2J")
    }

    fn nightly(action: AutomationAction) -> AutomationInfo {
        AutomationInfo {
            name: odd("nightly"),
            on: TriggerKind::Schedule,
            when: odd("every night"),
            project: Some(odd("shop")),
            action,
            channel: Some(odd("ops")),
            instruction: odd("Run the suite.\nSay what failed."),
            guards: vec![odd("at most 3 a day"), odd("off after 3 failures")],
            switch: AutomationSwitch::On,
            last: None,
            next_ms: None,
        }
    }

    /// Every word of an automation is forged's to give, most of them from
    /// its file: none reaches the terminal with an escape in it.
    #[test]
    fn an_automation_is_printed_without_escapes() {
        let a = nightly(AutomationAction::Bot { bot: odd("qa") });
        assert_eq!(
            line(&a, 0),
            "nightly                  on                 qa               every night"
        );
        assert_eq!(switched_on(&a), "nightly is on");
        assert_eq!(switched_off(&a), "nightly is off on this Mac");
        let fire = AutomationFire {
            event: odd("at 02:00"),
            outcome: FireOutcome::NoProject,
            run: None,
            workflow_run: None,
            fired_at_ms: 0,
        };
        let lines = shown(&a, &[fire], 0);
        assert_eq!(
            lines[..6],
            [
                "nightly · on",
                "  when    every night",
                "  project shop",
                "  bot     qa",
                "  in      #ops",
                "  does    Run the suite.\n          Say what failed.",
            ]
        );
        assert_eq!(
            lines[6],
            "  guards  at most 3 a day\n          off after 3 failures"
        );
        let happened = "at 02:00 · not started: its project isn't linked here";
        assert!(lines[7].ends_with(happened), "{lines:#?}");
        assert_eq!(lines.len(), 8);

        let flow = nightly(AutomationAction::Workflow {
            workflow: odd("heal"),
        });
        assert_eq!(shown(&flow, &[], 0)[3], "  starts  workflow heal");
        assert!(
            line(&flow, 0).contains(" workflow heal "),
            "{}",
            line(&flow, 0)
        );
    }
}
