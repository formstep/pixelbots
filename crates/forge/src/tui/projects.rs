//! Linking the code bots work on from the chat (`/link-project`): the
//! folder you wrote, for forged to check. Settings lists what's linked.

use super::app::{App, Effect, Request};
use forge::folders::Here;

/// `/link-project <folder>`: a folder's name may have spaces.
pub fn link(app: &mut App, args: &[&str]) -> Vec<Effect> {
    let folder = args.join(" ");
    if folder.trim().is_empty() {
        app.note(
            "/link-project needs the folder your code is in, e.g. `/link-project ~/code/shop`",
        );
        return Vec::new();
    }
    vec![Effect::Request(Request::LinkProject(
        Here::now().whole(&folder),
    ))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::commands::run;
    use std::path::PathBuf;

    #[test]
    fn the_folder_goes_to_forged_whole_and_none_gets_an_example() {
        let mut app = App::default();
        assert_eq!(
            run(&mut app, "link-project /code/web app"),
            [Effect::Request(Request::LinkProject(PathBuf::from(
                "/code/web app"
            )))]
        );
        assert_eq!(run(&mut app, "link-project"), []);
        let said = &app.entries().last().expect("a note").text;
        assert!(said.contains("/link-project ~/code/shop"), "{said}");
    }
}
