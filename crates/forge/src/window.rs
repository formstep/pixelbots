//! How to open Forge's window, which is the Mac app's (ADR 69): what `forge`
//! says without a command. It opens nothing itself.

use forge::text::quoted;

/// How to open the app on the Forge this terminal is set up for.
pub fn how_to_open() -> String {
    // Set to nothing it's not set, as `paths` reads it. Whole, as the app is
    // started in another folder than this.
    let set = std::env::var_os("FORGE_HOME").filter(|home| !home.is_empty());
    let home = set.and_then(|home| std::path::absolute(home).ok());
    let home = home.map(|home| home.display().to_string());
    let apart = std::env::var_os(crate::launch::NO_LAUNCHD).is_some();
    said(home.as_deref(), apart)
}

/// The same for the Forge in `home`, if it isn't the usual one; `apart` is
/// one that's no login item. The app has to be told both, or it would open
/// yours, or make the one kept apart your login item.
fn said(home: Option<&str>, apart: bool) -> String {
    const APP: &str = "Forge's window is the Mac app, for macOS 27";
    const MAKE: &str = "In Forge's repository, `bash apps/mac/scripts/build.sh` makes it.";
    if home.is_none() && !apart {
        return format!("{APP}: open Forge as you open any app.\n{MAKE}");
    }
    let opening = if home.is_some() {
        "This terminal is set up for another Forge than your own; to open that one:"
    } else {
        "This terminal keeps Forge out of login items; to open it the same way:"
    };
    let home = home.map_or_else(String::new, |home| {
        format!(" --env {}", quoted(&format!("FORGE_HOME={home}")))
    });
    let alone = if apart {
        format!(" --env {}=1", crate::launch::NO_LAUNCHD)
    } else {
        String::new()
    };
    format!(
        "{APP}. {opening}\n\
         \n  open -n{home}{alone} -a Forge\n\n{MAKE}"
    )
}

#[cfg(test)]
mod tests {
    use super::said;

    #[test]
    fn yours_opens_like_any_app() {
        let said = said(None, false);
        assert!(said.contains("open Forge as you open any app"), "{said}");
        assert!(!said.contains("--env"), "{said}");
    }

    /// Without its home the app would show your Forge, and without the
    /// second it would start this one as your login item.
    #[test]
    fn one_kept_apart_is_opened_as_itself() {
        let line = |home, apart| {
            let said = said(Some(home), apart);
            let line = said.lines().find(|line| line.starts_with("  open "));
            line.expect("a command").trim().to_string()
        };
        assert_eq!(
            line("/code/forge/.dogfood/home", true),
            "open -n --env FORGE_HOME=/code/forge/.dogfood/home --env FORGE_NO_LAUNCHD=1 -a Forge"
        );
        assert_eq!(
            line("/tmp/a try", false),
            "open -n --env 'FORGE_HOME=/tmp/a try' -a Forge"
        );
    }
}
