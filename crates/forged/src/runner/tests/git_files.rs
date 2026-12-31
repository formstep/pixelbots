//! Which file a git command that opens one names, from the top and from a
//! subfolder: each is refused where a redirect to it is.

use super::*;

/// Every file git may not open for a bot, refused before anything runs and
/// quoted as the bot wrote it. The factory and Forge's data are in the
/// subfolder, so that a relative path leads there from both. A name with
/// `..` or a `/` at its start never gets here: reading the command refuses
/// it.
#[test]
fn a_file_git_opens_is_refused_the_same_from_a_subfolder() {
    let f = fixture();
    let outside = f.root.parent().unwrap().join("outside");
    let sub = f.root.join("sub");
    let (factory, data) = (sub.join("factory"), sub.join("forge-data"));
    for dir in [&factory, &data] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(outside.join("secret"), "s").unwrap();
    let ws = Workspace::new(&f.root, &factory, &data).unwrap();
    for (cwd, to_sub) in [(&f.root, "sub/"), (&sub, "")] {
        std::fs::create_dir_all(cwd.join(".git")).unwrap();
        std::fs::write(cwd.join("mine.txt"), "m").unwrap();
        std::os::unix::fs::symlink(&outside, cwd.join("away")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret"), cwd.join("link")).unwrap();
        let checked = |file: &str| {
            let line = parse(&format!("git hash-object -w '{file}'")).unwrap();
            check_git_files(&line, &ws, cwd)
        };
        for (file, why) in [
            ("", "isn't a usable path"),
            (".", "isn't a usable path"),
            ("./", "isn't a usable path"),
            ("././.", "isn't a usable path"),
            ("away/secret", "is outside the workspace"),
            ("link", "is outside the workspace"),
            (".git/config", "is inside .git"),
            (".GIT/config", "is inside .git"),
            (&format!("{to_sub}factory/forge.toml"), "factory repository"),
            (&format!("{to_sub}forge-data/x"), "Forge's own data folder"),
        ] {
            let told = checked(file).expect_err(file);
            let named = format!(": `{file}` {why}");
            let named = if why.starts_with("is") {
                told.contains(&named)
            } else {
                told.contains(&format!(": `{file}` is in ")) && told.contains(why)
            };
            assert!(named, "{file} in {}: {told}", cwd.display());
        }
        for file in ["mine.txt", "new.txt"] {
            assert_eq!(checked(file), Ok(()), "{file}");
        }
    }
}
