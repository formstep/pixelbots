//! The built-in `starter` template (spec §5, §13.1; ADR 22).
//!
//! The bots Forge suggests at first launch, as files in the §13.2 layout,
//! built into Forge. A bot you add is written to the factory's own
//! `bots/<id>/`, and is yours to change from then on.

/// Every file of the starter, by its path in the template.
pub const FILES: &[(&str, &str)] = &[
    ("template.toml", include_str!("../starter/template.toml")),
    ("channels.toml", include_str!("../starter/channels.toml")),
    (
        "bots/product-owner/bot.toml",
        include_str!("../starter/bots/product-owner/bot.toml"),
    ),
    (
        "bots/product-owner/system.md",
        include_str!("../starter/bots/product-owner/system.md"),
    ),
    (
        "bots/domain-expert/bot.toml",
        include_str!("../starter/bots/domain-expert/bot.toml"),
    ),
    (
        "bots/domain-expert/system.md",
        include_str!("../starter/bots/domain-expert/system.md"),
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
        "bots/developer/bot.toml",
        include_str!("../starter/bots/developer/bot.toml"),
    ),
    (
        "bots/developer/system.md",
        include_str!("../starter/bots/developer/system.md"),
    ),
    (
        "bots/qa/bot.toml",
        include_str!("../starter/bots/qa/bot.toml"),
    ),
    (
        "bots/qa/system.md",
        include_str!("../starter/bots/qa/system.md"),
    ),
    (
        "bots/reviewer/bot.toml",
        include_str!("../starter/bots/reviewer/bot.toml"),
    ),
    (
        "bots/reviewer/system.md",
        include_str!("../starter/bots/reviewer/system.md"),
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
        "bots/retro-bot/bot.toml",
        include_str!("../starter/bots/retro-bot/bot.toml"),
    ),
    (
        "bots/retro-bot/system.md",
        include_str!("../starter/bots/retro-bot/system.md"),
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

/// The starter's bots, in the order first launch suggests them.
pub const BOTS: &[&str] = &[
    "product-owner",
    "domain-expert",
    "designer",
    "developer",
    "qa",
    "reviewer",
    "ops",
    "retro-bot",
    "architect",
];

/// The bot that the starter's `#retro` channel is for.
pub const RETRO_BOT: &str = "retro-bot";

/// The starter's file at `path`.
pub fn file(path: &str) -> Option<&'static str> {
    FILES
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, text)| *text)
}

/// Bot `id`'s `bot.toml` and `system.md`, if the starter has it.
pub fn bot(id: &str) -> Option<(&'static str, &'static str)> {
    let toml = file(&format!("bots/{id}/bot.toml"))?;
    Some((toml, file(&format!("bots/{id}/system.md"))?))
}

#[cfg(test)]
mod tests;
