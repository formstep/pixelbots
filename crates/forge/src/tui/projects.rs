//! Linking the code bots work on from the chat (`/link-project`): the
//! folder you wrote, for forged to check. Settings lists what's linked.

use super::app::{Effect, Request};
use super::commands::{Ran, Refusal};
use forge::folders::Here;

/// `/link-project <folder>`: a folder's name may have spaces.
pub fn link(args: &[&str]) -> Ran {
    let folder = args.join(" ");
    if folder.trim().is_empty() {
        return Err(Refusal::Words);
    }
    let folder = Here::now().whole(&folder);
    Ok(vec![Effect::Request(Request::LinkProject(folder))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::App;
    use crate::tui::commands::run;
    use std::path::PathBuf;

    #[test]
    fn the_folder_goes_to_forged_whole_and_none_is_asked_for() {
        let mut app = App::default();
        assert_eq!(
            run(&mut app, "link-project /code/web app"),
            [Effect::Request(Request::LinkProject(PathBuf::from(
                "/code/web app"
            )))]
        );
        assert_eq!(run(&mut app, "link-project"), []);
        assert_eq!(app.key_mode(), crate::tui::keys::KeyMode::Form);
    }
}
