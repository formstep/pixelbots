//! The tools a bot can call (spec §7.1, §8, §10.1): their names, what the
//! model is told about them, and running them.
//!
//! The agent loop journals every call as a step and checks its permission
//! first; this module parses a call and does the work. The file and command
//! tools work in the run's project folder; the board tools on its board;
//! an MCP server's tools where the server is (spec §11).

pub mod answering;
pub mod asking;
pub mod board;
pub mod bots;
pub mod briefs;
mod call;
pub mod card_comments;
pub mod command;
pub(crate) mod files;
pub mod knowledge;
pub mod mcp;
pub mod memory;
mod named;
pub mod notes;
mod outcome;
pub mod overview;
pub mod project_files;
pub mod projects;
pub mod proposals;
pub mod questions;
pub mod results;
pub mod skills;

pub use board::{BoardCall, BoardWrite};
pub use bots::{BotProposal, BotsCall};
pub use call::{Call, CommandArgs, OwnCall};
pub use files::{FileCall, FileChange, FileMemory, check_file_call, run_file_tool};
pub use memory::find::FindMemoriesArgs;
pub use memory::judge::{JudgeMemoriesArgs, MemoryVerdicts};
pub use memory::{DropMemoryArgs, MemoryDrop, MemorySave, SaveMemoryArgs};
pub use named::{Access, Tool};
pub use notes::{LeaveNoteArgs, NoteSend};
pub use outcome::{Cleared, Outcome, Write};
pub use overview::OverviewArgs;
pub use project_files::ProjectFileCall;
pub use projects::ProjectsCall;
pub use questions::AskBotArgs;
pub use questions::you::AskYouArgs;
pub use skills::SkillCall;
