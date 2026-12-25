//! Run budgets (spec §7.3).
//!
//! Every run has a token budget, a tool-call budget, a wall-clock limit and a
//! per-tool timeout, from `forge.toml` and overridable per bot (and per
//! workflow step later). A run that reaches a budget pauses and asks you
//! whether to continue; continuing grants one more allotment of what ran out.

use crate::config::{Bot, Factory, parse_duration};
use serde::{Deserialize, Serialize};

/// The limits a run works within.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub tokens: u64,
    pub tool_calls: u32,
    pub wall_time_ms: u64,
    /// How long one tool call may take before it's stopped.
    pub tool_timeout_ms: u64,
}

/// The per-tool timeout when the configuration can't be read (spec §8.2).
pub const TOOL_TIMEOUT_MS: u64 = 10 * 60 * 1000;

/// What a run is about to do, which decides the budgets that matter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Spends tokens.
    ModelTurn,
    /// Spends a tool call.
    ToolCall,
}

/// What a run has used so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Used {
    pub tokens: u64,
    pub tool_calls: u32,
    /// Time spent running; waiting for you doesn't count.
    pub wall_time_ms: u64,
}

str_enum!(
    /// Which budget ran out.
    Exhausted {
        Tokens => "tokens",
        ToolCalls => "tool_calls",
        WallTime => "wall_time",
    }
);

impl Exhausted {
    /// What continuing grants: one more allotment of what ran out.
    pub fn more(self, original: &Limits) -> String {
        let all = match self {
            Self::Tokens => count(original.tokens, "token"),
            Self::ToolCalls => count(original.tool_calls.into(), "tool call"),
            Self::WallTime => span(original.wall_time_ms),
        };
        let (n, things) = all.split_once(' ').unwrap_or((&all, ""));
        format!("{n} more {things}")
    }

    pub fn describe(self, limits: &Limits) -> String {
        match self {
            Self::Tokens => format!("its token budget ({})", count(limits.tokens, "token")),
            Self::ToolCalls => format!(
                "its tool-call budget ({})",
                count(limits.tool_calls.into(), "call")
            ),
            Self::WallTime => format!("its time limit ({})", span(limits.wall_time_ms)),
        }
    }
}

impl Limits {
    /// How long one command a workflow's check runs may take: the factory's
    /// `tool_timeout`.
    pub fn check_timeout_ms(factory: &Factory) -> u64 {
        parse_duration(&factory.forge.budgets.tool_timeout)
            .map_or(TOOL_TIMEOUT_MS, |s| s.saturating_mul(1000))
    }

    /// A bot's limits: its own `[budgets]`, else the factory's.
    pub fn for_bot(factory: &Factory, bot: &Bot) -> Self {
        let f = &factory.forge.budgets;
        let b = &bot.config.budgets;
        let ms = |own: Option<&String>, default: &str, fallback: u64| {
            own.and_then(|d| parse_duration(d))
                .or_else(|| parse_duration(default))
                .map_or(fallback, |s| s.saturating_mul(1000))
        };
        Self {
            tokens: b.tokens.unwrap_or(f.run_tokens),
            tool_calls: b.tool_calls.unwrap_or(f.run_tool_calls),
            wall_time_ms: ms(b.wall_time.as_ref(), &f.run_wall_time, 45 * 60 * 1000),
            tool_timeout_ms: ms(b.tool_timeout.as_ref(), &f.tool_timeout, TOOL_TIMEOUT_MS),
        }
    }

    /// The budget `used` has reached that stops `next`, if any: tokens stop
    /// a model turn, tool calls stop a tool call, time stops both.
    pub fn reached(&self, used: &Used, next: Next) -> Option<Exhausted> {
        match next {
            Next::ModelTurn if used.tokens >= self.tokens => Some(Exhausted::Tokens),
            Next::ToolCall if used.tool_calls >= self.tool_calls => Some(Exhausted::ToolCalls),
            _ if used.wall_time_ms >= self.wall_time_ms => Some(Exhausted::WallTime),
            _ => None,
        }
    }
}

/// A time span in words: seconds under a minute, else minutes.
fn span(ms: u64) -> String {
    if ms < 60_000 {
        count(ms.div_ceil(1000), "second")
    } else {
        count(ms.div_ceil(60_000), "minute")
    }
}

/// `n` things, in the singular for one.
fn count(n: u64, thing: &str) -> String {
    if n == 1 {
        format!("1 {thing}")
    } else {
        format!("{n} {thing}s")
    }
}

/// A run's budgets: the limits in force, and the allotment each "continue"
/// adds to what ran out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunBudget {
    pub limits: Limits,
    pub allotment: Limits,
}

impl RunBudget {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            allotment: limits,
        }
    }

    /// You let the run continue past `what`: one more allotment of it.
    pub fn extend(&mut self, what: Exhausted) {
        let (l, a) = (&mut self.limits, &self.allotment);
        match what {
            Exhausted::Tokens => l.tokens = l.tokens.saturating_add(a.tokens),
            Exhausted::ToolCalls => l.tool_calls = l.tool_calls.saturating_add(a.tool_calls),
            Exhausted::WallTime => l.wall_time_ms = l.wall_time_ms.saturating_add(a.wall_time_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        tokens: 1000,
        tool_calls: 3,
        wall_time_ms: 60_000,
        tool_timeout_ms: TOOL_TIMEOUT_MS,
    };

    #[test]
    fn each_step_is_stopped_only_by_what_it_spends() {
        for next in [Next::ModelTurn, Next::ToolCall] {
            assert_eq!(LIMITS.reached(&Used::default(), next), None);
        }
        let used = Used {
            tokens: 1000,
            tool_calls: 3,
            wall_time_ms: 0,
        };
        assert_eq!(
            LIMITS.reached(&used, Next::ModelTurn),
            Some(Exhausted::Tokens)
        );
        assert_eq!(
            LIMITS.reached(&used, Next::ToolCall),
            Some(Exhausted::ToolCalls)
        );
        let used = Used {
            tokens: 1000,
            tool_calls: 0,
            wall_time_ms: 0,
        };
        assert_eq!(
            LIMITS.reached(&used, Next::ToolCall),
            None,
            "the calls of a turn already paid for still run"
        );
        let used = Used {
            tokens: 10,
            tool_calls: 0,
            wall_time_ms: 60_000,
        };
        assert_eq!(
            LIMITS.reached(&used, Next::ToolCall),
            Some(Exhausted::WallTime)
        );
        assert_eq!(
            LIMITS.reached(&used, Next::ModelTurn),
            Some(Exhausted::WallTime)
        );
    }

    #[test]
    fn a_bot_budget_wins_over_the_factory() {
        let dir = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let p = dir.path().join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write(
            "forge.toml",
            "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 3\n\
             [chat]\ndefault_bot = \"developer\"\n[budgets]\nrun_wall_time = \"90s\"\n",
        );
        write(
            "bots/developer/bot.toml",
            "[bot]\nid = \"developer\"\nname = \"Developer\"\n[budgets]\ntool_calls = 7\n",
        );
        write("bots/developer/system.md", "You write code.");
        let factory = crate::config::load_factory(dir.path()).expect("loads");
        let developer = &factory.bots["developer"];
        let limits = Limits::for_bot(&factory, developer);
        assert_eq!(limits.tool_calls, 7, "the bot's own");
        assert_eq!(limits.tokens, 400_000, "the factory's default");
        assert_eq!(limits.wall_time_ms, 90_000);
        assert_eq!(limits.tool_timeout_ms, 10 * 60 * 1000);
    }

    #[test]
    fn continuing_adds_one_more_allotment_of_what_ran_out() {
        let mut budget = RunBudget::new(LIMITS);
        budget.extend(Exhausted::ToolCalls);
        assert_eq!(budget.limits.tool_calls, 6);
        assert_eq!(budget.limits.tokens, LIMITS.tokens, "other budgets stay");
        budget.extend(Exhausted::ToolCalls);
        assert_eq!(budget.limits.tool_calls, 9);
        budget.extend(Exhausted::WallTime);
        assert_eq!(budget.limits.wall_time_ms, 120_000);
        assert_eq!(
            Exhausted::WallTime.describe(&LIMITS),
            "its time limit (1 minute)"
        );
        assert_eq!(Exhausted::ToolCalls.more(&LIMITS), "3 more tool calls");
        let short = Limits {
            wall_time_ms: 1000,
            ..LIMITS
        };
        assert_eq!(
            Exhausted::WallTime.describe(&short),
            "its time limit (1 second)"
        );
        let long = Limits {
            wall_time_ms: 45 * 60_000,
            ..LIMITS
        };
        assert_eq!(Exhausted::WallTime.more(&long), "45 more minutes");
        let one = Limits {
            tool_calls: 1,
            ..LIMITS
        };
        assert_eq!(
            Exhausted::ToolCalls.describe(&one),
            "its tool-call budget (1 call)"
        );
        assert_eq!(Exhausted::ToolCalls.more(&one), "1 more tool call");
    }
}
