use super::*;
use crate::config::BotToml;

fn put(top: &Path, rel: &str, text: &str) {
    let path = top.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The repo of `docs/design/Launch.html`.
fn shop() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path();
    put(top, "api/Cargo.toml", "[package]\nname = \"api\"\n");
    put(top, "api/src/main.rs", "fn main() {}\n");
    put(
        top,
        "web/package.json",
        r#"{ "dependencies": { "react": "19" }, "devDependencies": { "@playwright/test": "1", "typescript": "5" } }"#,
    );
    put(top, "web/src/App.tsx", "export {}\n");
    put(top, ".github/workflows/ci.yml", "on: push\n");
    put(top, "Dockerfile", "FROM scratch\n");
    dir
}

#[test]
fn what_the_repo_holds_is_said_in_a_sentence() {
    let dir = shop();
    let repo = read(dir.path(), Bounds::default()).unwrap();
    assert_eq!(
        said(&repo),
        "a Rust project in api/ with cargo test, a TypeScript web app in web/ with Playwright \
         tests, and CI on GitHub Actions"
    );
    assert!(repo.signs.deploys && repo.signs.screens && repo.signs.tests && !repo.more);
    let empty = tempfile::tempdir().unwrap();
    let nothing = read(empty.path(), Bounds::default()).unwrap();
    assert_eq!(said(&nothing), "no code I know by its files");
}

/// Never through a link, never past the bounds, never into what tools
/// fill, and a big file only named.
#[test]
fn the_read_is_bounded() {
    let outside = shop();
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path();
    std::os::unix::fs::symlink(outside.path(), top.join("linked")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("api/Cargo.toml"),
        top.join("Cargo.toml"),
    )
    .unwrap();
    put(top, "a/b/c/d/e/go.mod", "module deep\n");
    put(top, "node_modules/x/Cargo.toml", "");
    put(top, ".hidden/Cargo.toml", "");
    let big = format!("{{ \"react\": 1, \"pad\": \"{}\" }}", "x".repeat(2048));
    put(top, "web/package.json", &big);
    let small = Bounds {
        bytes: 1024,
        ..Bounds::default()
    };
    let repo = read(top, small).unwrap();
    let found: Vec<(&str, Kind, bool)> = repo
        .projects
        .iter()
        .map(|p| (p.at.as_str(), p.kind, p.web))
        .collect();
    assert_eq!(found, [("web/", Kind::JavaScript, false)], "{repo:?}");
    assert!(!repo.more);

    // Exactly as many as it may look at isn't more.
    let exact = tempfile::tempdir().unwrap();
    put(exact.path(), "Cargo.toml", "");
    let one = Bounds {
        entries: 1,
        ..Bounds::default()
    };
    assert!(!read(exact.path(), one).unwrap().more);

    put(top, "a/go.mod", "module shallow\n");
    let few = Bounds {
        entries: 3,
        ..Bounds::default()
    };
    let cut = read(top, few).unwrap();
    assert!(cut.more);
    assert!(said(&cut).ends_with("(I stopped before the end: it's big)"));
}

/// A folder's name is the repo's words: shown as it is, never as what a
/// screen would make of it.
#[test]
fn a_folders_name_is_escaped_and_cut_short() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "ap\u{202e}i/Cargo.toml", "");
    put(dir.path(), &format!("{}/go.mod", "n".repeat(60)), "");
    let s = said(&read(dir.path(), Bounds::default()).unwrap());
    assert!(s.contains("ap\\u{202e}i/"), "{s}");
    assert!(s.chars().all(|c| unfit(c).is_none()), "{s}");
    assert!(s.contains(&format!("in {}…", "n".repeat(40))), "{s}");
}

fn unticked(suggested: &[Suggestion]) -> Vec<(&str, &str)> {
    suggested
        .iter()
        .filter_map(|s| Some((s.bot, s.why?)))
        .collect()
}

#[test]
fn bots_you_dont_seem_to_need_start_unticked_with_the_reason() {
    let dir = shop();
    let repo = read(dir.path(), Bounds::default()).unwrap();
    let all = suggest(Some(&repo), "Turn my requests into working features");
    assert_eq!(
        all.iter().map(|s| s.bot).collect::<Vec<_>>(),
        starter::BOTS,
        "every starter bot, in order"
    );
    assert_eq!(
        unticked(&all),
        [("architect", "add later if the codebase grows")]
    );

    // Not read: from your answer alone.
    let none = suggest(None, "");
    assert_eq!(
        unticked(&none),
        [
            ("designer", "no screens found in the repo"),
            ("qa", "no tests found in the repo"),
            ("ops", "nothing in the repo deploys it yet"),
            ("architect", "add later if the codebase grows"),
        ]
    );
    let asked = suggest(
        None,
        "Review and TEST every change, and keep an eye on production.",
    );
    assert_eq!(
        unticked(&asked),
        [
            ("designer", "no screens found in the repo"),
            ("architect", "add later if the codebase grows"),
        ]
    );
    // A short key is a word of its own: "product" isn't "prod", nor
    // "plugin" "ui".
    let unrelated = suggest(None, "a product with plugins");
    let unrelated = unticked(&unrelated);
    assert!(unrelated.contains(&("ops", "nothing in the repo deploys it yet")));
    assert!(unrelated.contains(&("designer", "no screens found in the repo")));
    let prod = suggest(None, "deploys to prod");
    let prod = unticked(&prod);
    assert!(prod.iter().all(|(bot, _)| *bot != "ops"), "{prod:?}");
}

#[test]
fn a_bots_permissions_are_said_in_words() {
    let said = |id: &str| {
        let (toml, _) = starter::bot(id).unwrap();
        summary(&toml::from_str::<BotToml>(toml).unwrap().permissions)
    };
    assert_eq!(
        said("developer"),
        "edits files, commits on its branch, asks before it pushes, asks before commands"
    );
    assert_eq!(said("ops"), "reads files only, asks before commands");
    assert_eq!(
        said("lead"),
        "asks before it edits files, makes and changes cards, asks before commands"
    );
}
