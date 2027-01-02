//! The built-in `starter` template (spec §5, §13.1; ADR 22).
//!
//! The bots Forge ships, as files in the §13.2 layout, built into Forge. A
//! new factory has the lead of them, which proposes others as they're needed
//! (ADR 51); `pixelbots factory init --bots` makes more at once. Each is written
//! to the factory's own `bots/<id>/`, and is yours to change from then on.

/// Every file of the starter, by its path in the template.
pub const FILES: &[(&str, &str)] = &[
    ("template.toml", include_str!("../starter/template.toml")),
    (
        "bots/lead/bot.toml",
        include_str!("../starter/bots/lead/bot.toml"),
    ),
    (
        "bots/lead/system.md",
        include_str!("../starter/bots/lead/system.md"),
    ),
    (
        "bots/glossary-keeper/bot.toml",
        include_str!("../starter/bots/glossary-keeper/bot.toml"),
    ),
    (
        "bots/glossary-keeper/system.md",
        include_str!("../starter/bots/glossary-keeper/system.md"),
    ),
    (
        "bots/designer/bot.toml",
        include_str!("../starter/bots/designer/bot.toml"),
    ),
    (
        "bots/designer/system.md",
        include_str!("../starter/bots/designer/system.md"),
    ),
    (
        "bots/backend-developer/bot.toml",
        include_str!("../starter/bots/backend-developer/bot.toml"),
    ),
    (
        "bots/backend-developer/system.md",
        include_str!("../starter/bots/backend-developer/system.md"),
    ),
    (
        "bots/tester/bot.toml",
        include_str!("../starter/bots/tester/bot.toml"),
    ),
    (
        "bots/tester/system.md",
        include_str!("../starter/bots/tester/system.md"),
    ),
    (
        "bots/code-reviewer/bot.toml",
        include_str!("../starter/bots/code-reviewer/bot.toml"),
    ),
    (
        "bots/code-reviewer/system.md",
        include_str!("../starter/bots/code-reviewer/system.md"),
    ),
    (
        "bots/ops/bot.toml",
        include_str!("../starter/bots/ops/bot.toml"),
    ),
    (
        "bots/ops/system.md",
        include_str!("../starter/bots/ops/system.md"),
    ),
    (
        "bots/process-coach/bot.toml",
        include_str!("../starter/bots/process-coach/bot.toml"),
    ),
    (
        "bots/process-coach/system.md",
        include_str!("../starter/bots/process-coach/system.md"),
    ),
    (
        "bots/architect/bot.toml",
        include_str!("../starter/bots/architect/bot.toml"),
    ),
    (
        "bots/architect/system.md",
        include_str!("../starter/bots/architect/system.md"),
    ),
];

/// The same opt-in routines exercised by the development factory. Installing
/// them as a template keeps both switches off on each Mac.
pub const IMPROVEMENT: &[(&str, &str)] = &[
    (
        "template.toml",
        include_str!("../../../forge/templates/improvement/template.toml"),
    ),
    (
        "routines/card-retro.toml",
        include_str!("../../../forge/templates/improvement/routines/card-retro.toml"),
    ),
    (
        "routines/weekly-audit.toml",
        include_str!("../../../forge/templates/improvement/routines/weekly-audit.toml"),
    ),
];

/// The starter's bots, the lead first.
pub const BOTS: &[&str] = &[
    "lead",
    "glossary-keeper",
    "designer",
    "backend-developer",
    "tester",
    "code-reviewer",
    "ops",
    "process-coach",
    "architect",
];

/// Only explicit factory initialization assigns these. A proposed pixelbot
/// inherits its reference role's permissions alone (ADR 51).
pub fn skills(role: &str) -> &'static [&'static str] {
    match role {
        "lead" => &["factory-auditor", "automation-advisor"],
        "process-coach" => &[
            "retrospective",
            "skill-creator",
            "factory-auditor",
            "automation-advisor",
        ],
        "tester" | "code-reviewer" => &["skill-evaluator"],
        "glossary-keeper" => &["knowledge-maintainer"],
        _ => &[],
    }
}

/// The starter's file at `path`.
fn file(path: &str) -> Option<&'static str> {
    FILES
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, text)| *text)
}

/// Bot `id`'s `bot.toml` and `system.md`, if the starter has it.
pub fn bot(id: &str) -> Option<(&'static str, &'static str)> {
    // Pending proposals in existing factories retain their original model
    // name and exactly the same permissions. New proposals list BOTS only.
    let id = match id {
        "developer" => "backend-developer",
        "domain-expert" => "glossary-keeper",
        "qa" => "tester",
        "reviewer" => "code-reviewer",
        "retro-bot" => "process-coach",
        id => id,
    };
    let toml = file(&format!("bots/{id}/bot.toml"))?;
    Some((toml, file(&format!("bots/{id}/system.md"))?))
}

#[cfg(test)]
mod tests;
