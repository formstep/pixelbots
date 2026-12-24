//! `forge routine`: what starts bots without you typing (spec §9.1),
//! switching it on and off on this Mac, and the kill switch.

use clap::Subcommand;
use forge::Client;
use forge::routines::{
    RESUME_IN_SHELL, came_of, near, none_start, starts, switch, switched_off, switched_on, times,
};
use forge::text::clean;
use forge_proto::{
    FactoryParams, RoutineAction, RoutineFire, RoutineHistoryParams, RoutineInfo, RoutineList,
    RoutineParams, RoutineStarted, RoutinesPaused, method,
};

#[derive(Subcommand)]
pub enum RoutineCommand {
    /// The routines in `routines/`, and how each is on this Mac.
    List,
    /// One routine: when it starts its bot, what holds it back, and what
    /// last happened to it.
    Show { name: String },
    /// Let one start its bot on this Mac again.
    On { name: String },
    /// Stop one from starting its bot on this Mac.
    Off { name: String },
    /// Start one's bot now, whatever it waits for.
    Run { name: String },
    /// Pause every routine until `resume-all`.
    PauseAll,
    /// Let them start again; what they missed meanwhile starts nothing.
    ResumeAll,
}

pub async fn routine(
    client: &Client,
    factory: Option<String>,
    command: RoutineCommand,
) -> anyhow::Result<()> {
    let params = |name| RoutineParams {
        factory: factory.clone(),
        name,
    };
    match command {
        RoutineCommand::List => list(client, factory).await?,
        RoutineCommand::Show { name } => show(client, factory, name).await?,
        RoutineCommand::On { name } => {
            let now: RoutineInfo = client.call(method::ROUTINE_ENABLE, params(name)).await?;
            println!("{}", switched_on(&now));
        }
        RoutineCommand::Off { name } => {
            let now: RoutineInfo = client.call(method::ROUTINE_DISABLE, params(name)).await?;
            println!("{}", switched_off(&now));
        }
        RoutineCommand::Run { name } => {
            let run: RoutineStarted = client.call(method::ROUTINE_RUN_NOW, params(name)).await?;
            println!("{}", forge::routines::started(&run));
        }
        RoutineCommand::PauseAll => {
            let paused: RoutinesPaused = client
                .call(method::ROUTINE_PAUSE_ALL, FactoryParams { factory })
                .await?;
            println!("{}", forge::routines::paused(&paused, RESUME_IN_SHELL));
        }
        RoutineCommand::ResumeAll => {
            let () = client
                .call(method::ROUTINE_RESUME_ALL, FactoryParams { factory })
                .await?;
            println!("{}", forge::routines::RESUMED);
        }
    }
    Ok(())
}

async fn list(client: &Client, factory: Option<String>) -> anyhow::Result<()> {
    let list: RoutineList = client
        .call(method::ROUTINE_LIST, FactoryParams { factory })
        .await?;
    if list.routines.is_empty() {
        println!("No routines: each is a file in routines/.");
        return Ok(());
    }
    let now = jiff::Timestamp::now().as_millisecond();
    for a in &list.routines {
        println!("{}", line(a, now));
    }
    if let Some(why) = none_start(&list, RESUME_IN_SHELL) {
        println!("None starts anything here: {}.", clean(&why));
    }
    Ok(())
}

async fn show(client: &Client, factory: Option<String>, name: String) -> anyhow::Result<()> {
    let params = RoutineParams {
        factory: factory.clone(),
        name: name.clone(),
    };
    let a: RoutineInfo = client.call(method::ROUTINE_GET, params).await?;
    let params = RoutineHistoryParams {
        factory,
        name,
        limit: 10,
    };
    let fires: Vec<RoutineFire> = client.call(method::ROUTINE_HISTORY, params).await?;
    let now = jiff::Timestamp::now().as_millisecond();
    for line in shown(&a, &fires, now) {
        println!("{line}");
    }
    Ok(())
}

/// One routine as `forge routine show` prints it: how it is here,
/// when it starts what, what holds it back, then what last happened to it.
fn shown(a: &RoutineInfo, fires: &[RoutineFire], now_ms: i64) -> Vec<String> {
    let mut lines = vec![
        format!("{} · {}", clean(&a.name), switch(a)),
        format!("  when    {}", clean(&a.when)),
    ];
    if let Some(project) = &a.project {
        lines.push(format!("  project {}", clean(project)));
    }
    match &a.action {
        RoutineAction::Bot { bot } => {
            lines.push(format!("  bot     {}", clean(bot)));
            if let Some(channel) = &a.channel {
                lines.push(format!("  in      #{}", clean(channel)));
            }
            lines.push(format!(
                "  does    {}",
                clean(&a.instruction).replace('\n', "\n          ")
            ));
        }
        RoutineAction::Workflow { workflow } => {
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
fn line(a: &RoutineInfo, now_ms: i64) -> String {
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
    use forge_proto::{FireOutcome, RoutineSwitch, TriggerKind};

    /// `word` with an escape sequence that clears the screen in it.
    fn odd(word: &str) -> String {
        format!("{word}\u{1b}[2J")
    }

    fn nightly(action: RoutineAction) -> RoutineInfo {
        RoutineInfo {
            name: odd("nightly"),
            on: TriggerKind::Schedule,
            when: odd("every night"),
            project: Some(odd("shop")),
            action,
            channel: Some(odd("ops")),
            instruction: odd("Run the suite.\nSay what failed."),
            guards: vec![odd("at most 3 a day"), odd("off after 3 failures")],
            switch: RoutineSwitch::On,
            last: None,
            next_ms: None,
        }
    }

    /// Every word of a routine is forged's to give, most of them from
    /// its file: none reaches the terminal with an escape in it.
    #[test]
    fn a_routine_is_printed_without_escapes() {
        let a = nightly(RoutineAction::Bot { bot: odd("qa") });
        assert_eq!(
            line(&a, 0),
            "nightly                  on                 qa               every night"
        );
        assert_eq!(switched_on(&a), "nightly is on");
        assert_eq!(switched_off(&a), "nightly is off on this Mac");
        let fire = RoutineFire {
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

        let flow = nightly(RoutineAction::Workflow {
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
