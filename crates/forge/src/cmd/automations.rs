//! `forge automation`: what starts bots without you typing (spec §9.1),
//! switching it on and off on this Mac, and the kill switch.

use clap::Subcommand;
use forge::Client;
use forge::automations::{came_of, near, none_start, switch, times};
use forge::text::clean;
use forge_proto::{
    AutomationFire, AutomationHistoryParams, AutomationInfo, AutomationList, AutomationParams,
    AutomationsPaused, FactoryParams, RunSummary, method,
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
            println!("{} is on", now.name);
        }
        AutomationCommand::Off { name } => {
            let now: AutomationInfo = client
                .call(method::AUTOMATION_DISABLE, params(name))
                .await?;
            println!("{} is off on this Mac", now.name);
        }
        AutomationCommand::Run { name } => {
            let run: RunSummary = client
                .call(method::AUTOMATION_RUN_NOW, params(name))
                .await?;
            println!("{} started as run #{}", run.bot, run.number);
        }
        AutomationCommand::PauseAll => {
            let paused: AutomationsPaused = client
                .call(method::AUTOMATION_PAUSE_ALL, FactoryParams { factory })
                .await?;
            println!("{}", paused_words(&paused));
        }
        AutomationCommand::ResumeAll => {
            let () = client
                .call(method::AUTOMATION_RESUME_ALL, FactoryParams { factory })
                .await?;
            println!("Automations start their bots again.");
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
    println!("{} · {}", a.name, switch(&a));
    println!("  when    {}", clean(&a.when));
    if let Some(project) = &a.project {
        println!("  project {project}");
    }
    println!("  bot     {}", a.bot);
    println!(
        "  does    {}",
        clean(&a.instruction).replace('\n', "\n          ")
    );
    println!("  guards  {}", a.guards.join("\n          "));
    for fire in fires {
        println!(
            "  {:<15} {}",
            near(fire.fired_at_ms, now),
            clean(&came_of(&fire))
        );
    }
    Ok(())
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
        a.name,
        switch(a),
        a.bot,
        clean(&a.when)
    )
}

/// What pausing them all did, with the runs it left going.
pub fn paused_words(paused: &AutomationsPaused) -> String {
    let what = "No automation starts anything until you let them again";
    if paused.under_way.is_empty() {
        return format!("{what}.");
    }
    let runs: Vec<String> = paused.under_way.iter().map(|n| format!("#{n}")).collect();
    format!(
        "{what}. Still going, yours to cancel: run {}.",
        runs.join(", ")
    )
}
