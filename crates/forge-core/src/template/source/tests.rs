use super::*;

#[test]
fn https_and_a_folder_on_this_mac_are_sources() {
    let url = "https://github.com/acme/templates.git";
    assert_eq!(Source::parse(url), Ok(Source::Https(url.into())));
    for local in ["/Users/me/templates", "file:///Users/me/templates"] {
        assert_eq!(
            Source::parse(local),
            Ok(Source::Local("/Users/me/templates".into())),
            "{local}"
        );
    }
}

#[test]
fn every_other_source_is_refused_before_git_sees_it() {
    for (url, said) in [
        ("", "name the template's repository"),
        ("https://tok@github.com/a/b", "without credentials"),
        ("https://me:pw@github.com/a/b", "without credentials"),
        ("https:///a/b", "names no host"),
        ("https://github.com/a/b?token=x", "no query or fragment"),
        ("https://github.com/a/b#x", "no query or fragment"),
        ("http://github.com/a/b", "not http, ssh"),
        ("ssh://git@github.com/a/b", "not http, ssh"),
        ("git://github.com/a/b", "not http, ssh"),
        ("git@github.com:a/b.git", "not http, ssh"),
        ("ext::sh -c touch% /tmp/x", "printable ASCII, with no space"),
        ("ext::sh", "git's other transports"),
        ("fd::3", "git's other transports"),
        ("-uupload-pack=touch", "not http, ssh"),
        ("templates", "its path from /"),
        ("file://host/a", "its path from /"),
        ("/a\nb", "printable ASCII"),
        ("https://gith\u{fc}b.com/a", "printable ASCII"),
    ] {
        let err = Source::parse(url).expect_err(url);
        assert!(err.contains(said), "{url}: {err}");
    }
}

#[test]
fn a_ref_is_one_name() {
    for at in ["main", "v1.2.0", "release/2026-12", "0123abcd", "a_b"] {
        assert_eq!(check_at(at), Ok(()), "{at}");
    }
    for at in [
        "",
        "-n",
        "--upload-pack=x",
        "main:refs/heads/x",
        "+main",
        "main..dev",
        "main^",
        "main~1",
        "ma*",
        "HEAD@{1}",
        "a b",
        "/main",
        "main/",
        "main.lock",
        "main.LOCK",
        "a//b",
        "a/.b",
        ".hidden",
    ] {
        assert!(check_at(at).is_err(), "{at}");
    }
    assert!(check_at(&"a".repeat(201)).is_err());
}

#[test]
fn a_folder_is_a_path_of_names_in_the_repository() {
    for folder in ["", "retro", "templates/retro", "a.b/c-d"] {
        assert_eq!(check_folder(folder), Ok(()), "{folder}");
    }
    for folder in [
        "/etc",
        "..",
        "a/../b",
        "a//b",
        "a/",
        ".git",
        "a/.GIT",
        "-x",
        "a:b",
        "caf\u{e9}",
    ] {
        assert!(check_folder(folder).is_err(), "{folder}");
    }
}
