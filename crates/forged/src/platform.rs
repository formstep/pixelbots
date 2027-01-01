//! What forged needs from the operating system: a start with nothing open
//! that isn't its own, a single-instance lock,
//! private folders, real paths of open files, process groups, the
//! sandbox around a bot's commands, notifications, your login environment
//! and the secret store (Keychain on macOS).
//!
//! This is protected code (spec §22.2): changes here are never auto-merged.

pub mod beneath;
pub mod clone;
pub mod inherited;
pub mod lock;
pub mod login_env;
pub mod notify;
pub mod process;
pub mod realpath;
pub mod rename;
pub mod sandbox;
pub mod secrets;
