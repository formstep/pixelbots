//! What forged needs from the operating system: a single-instance lock,
//! private folders and the secret store (Keychain on macOS).
//!
//! This is protected code (spec §22.2): changes here are never auto-merged.

pub mod lock;
pub mod secrets;
