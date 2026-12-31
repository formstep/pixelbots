//! Pure domain logic for Forge (spec §14.3).
//!
//! This crate knows nothing about tokio, SQL, HTTP, MCP or the TUI. Everything
//! here is deterministic and fast to test: ids, the factory configuration and
//! its validation, the command parser, permission rules, run states and the
//! authorization model.

/// An enum whose variants each have one name, the same in Rust, in SQL rows
/// and on the wire: `as_str`, `parse`, `ALL`, `Display` and serde all use it.
macro_rules! str_enum {
    ($(#[$meta:meta])* $name:ident {
        $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        pub enum $name { $($(#[$vmeta])* #[serde(rename = $text)] $variant),+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub fn parse(s: &str) -> Option<Self> {
                match s { $($text => Some(Self::$variant),)+ _ => None }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.as_str())
            }
        }
    };
}

pub mod address;
pub mod approval;
pub mod arrival;
pub mod authz;
pub mod board;
pub mod browser;
pub mod budget;
pub mod caller;
pub mod chat;
pub mod command;
pub mod config;
pub mod conversation;
pub mod descriptors;
pub mod diff;
pub mod digest;
pub mod face;
pub mod files;
pub mod git;
pub mod github;
pub mod glossary;
pub mod ids;
pub mod launch;
pub mod memory;
pub mod new_bot;
pub mod permissions;
pub mod project;
pub mod project_files;
pub mod redact;
pub mod routine;
pub mod run;
pub mod schedule;
pub mod secret;
pub mod standing;
pub mod starter;
pub mod template;
pub mod text;
pub mod trust;
pub mod words;
pub mod workflow;

pub use ids::{Clock, IdGen, RunId, Slug, SystemClock, UuidV7};
