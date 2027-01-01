//! `forge dogfood`: the Forge that develops Forge, kept inside the clone of
//! the Forge repository you're in (spec §22.1).
//!
//! It's another Forge than yours: a build, a data folder and a checkout of
//! its own, all in `.dogfood/`, which Git ignores. What's here finds that
//! folder, makes it, and starts the Forge in it; that one does the rest.

mod place;

use super::confirmed;
use anyhow::{Context, bail};
use clap::{Args, Subcommand};
use place::Place;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::os::unix::process::CommandExt;

#[derive(Args)]
#[command(
    override_usage = "pixelbots dogfood [COMMAND]",
    after_help = "Run another command in the development factory: `pixelbots dogfood approval list`"
)]
pub struct Dogfood {
    #[command(subcommand)]
    command: Option<DogfoodCommand>,
}

#[derive(Subcommand)]
enum DogfoodCommand {
    /// Build what the bots have brought in, and run that from now on.
    Install {
        /// Go back to the build before it; again, forward.
        #[arg(long)]
        back: bool,
    },
    #[command(external_subcommand)]
    There(Vec<OsString>),
}

/// Do what's asked in the Pixelbots kept in this repository, which is made
/// first if there's none.
pub fn run(asked: Dogfood) -> anyhow::Result<()> {
    let here = std::env::current_dir().context("can't tell which folder this is")?;
    let place = Place::of(&here)?;
    match asked.command {
        Some(DogfoodCommand::Install { back }) if place.is_made() => place.install(back),
        Some(DogfoodCommand::Install { back: true }) => {
            bail!("there's no build to go back to; `pixelbots dogfood` makes the first one")
        }
        // Making it installs it.
        Some(DogfoodCommand::Install { back: false }) => place.make(),
        Some(DogfoodCommand::There(words)) if place.is_made() => go_on(&place, &words),
        Some(DogfoodCommand::There(_)) => {
            bail!("this repository has no Pixelbots of its own yet; `pixelbots dogfood` makes it")
        }
        None => open(&place),
    }
}

/// Say how to open it: made first, or upgraded if you say so.
fn open(place: &Place) -> anyhow::Result<()> {
    if !place.is_made() {
        place.make()?;
    } else if std::io::stdin().is_terminal()
        && let Some(newer) = place.not_installed()
        && confirmed(&format!("{newer}. Build and install it now?"), false)?
    {
        place.install(false)?;
    }
    go_on(place, &[])
}

/// Go on as the pixelbots of `place`, in its folder, with `words`.
fn go_on(place: &Place, words: &[OsString]) -> anyhow::Result<()> {
    let mut forge = place.forge();
    let failed = forge.args(words).exec();
    Err(failed).with_context(|| format!("can't start {}", forge.get_program().display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        dogfood: Dogfood,
    }

    #[test]
    fn what_isnt_its_own_is_the_other_forges_to_read() {
        let read = |words: &[&str]| {
            let words = std::iter::once("dogfood").chain(words.iter().copied());
            Cli::try_parse_from(words).expect("read").dogfood.command
        };
        assert!(read(&[]).is_none());
        assert!(matches!(
            read(&["install", "--back"]),
            Some(DogfoodCommand::Install { back: true })
        ));
        let given = ["say", "--card", "80", "@developer hi", "--help"];
        let Some(DogfoodCommand::There(words)) = read(&given) else {
            panic!("not passed on");
        };
        assert_eq!(words, given);
    }
}
