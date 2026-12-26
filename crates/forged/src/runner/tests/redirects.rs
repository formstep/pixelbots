//! Which file a redirect names when its command runs in a subfolder, and
//! that what's refused at the top is refused from there too.

use super::*;

/// Run `line` in `cwd`, wherever that is by now.
async fn run_at(ws: &Workspace, line: &str, cwd: &Path) -> Result<Finished, RunError> {
    run(Job {
        line: &parse(line).unwrap(),
        workspace: ws,
        cwd: cwd.to_path_buf(),
        env: env(),
        git_env: env(),
        sandbox: None,
        timeout: Duration::from_secs(20),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
}

fn held(at: &Path) -> String {
    std::fs::read_to_string(at).unwrap()
}

/// As in a shell: `<`, `>`, `>>`, `2>` and `2>>` name files from the folder
/// the command runs in, and one of the same name at the top stays as it was.
#[tokio::test]
async fn a_redirects_file_starts_from_the_folder_the_command_runs_in() {
    let f = fixture();
    let sub = f.root.join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("in.txt"), "z\ny\n").unwrap();
    for name in ["out.txt", "err.txt"] {
        std::fs::write(f.root.join(name), "top").unwrap();
    }
    for line in [
        "sort < in.txt > out.txt",
        "echo more >> out.txt",
        "ls missing-1 2> err.txt",
        "ls missing-2 2>> err.txt",
        "echo deep > new/deep.txt",
    ] {
        run_at(&f.ws, line, &sub).await.expect(line);
    }
    assert_eq!(held(&sub.join("out.txt")), "y\nz\nmore\n");
    let err = held(&sub.join("err.txt"));
    assert!(
        err.contains("missing-1") && err.contains("missing-2"),
        "{err}"
    );
    assert_eq!(held(&sub.join("new/deep.txt")), "deep\n");
    assert_eq!(held(&f.root.join("out.txt")), "top");
    assert_eq!(held(&f.root.join("err.txt")), "top");
    assert_eq!(held(&f.root.join("in.txt")), "b\na\nc\n");
    assert!(!f.root.join("new").exists());

    // An absolute path inside is itself, wherever the command runs.
    let absolute = format!("echo there > {}", f.root.join("abs.txt").display());
    run_at(&f.ws, &absolute, &sub).await.expect("inside");
    assert_eq!(held(&f.root.join("abs.txt")), "there\n");
}

/// Every file a redirect may not touch, from the top and from a subfolder:
/// refused before anything runs. The factory is in the subfolder here, so
/// that a relative path leads there from both.
#[tokio::test]
async fn a_redirect_is_refused_the_same_from_a_subfolder() {
    let f = fixture();
    let base = f.root.parent().unwrap();
    let (sub, outside) = (f.root.join("sub"), base.join("outside"));
    std::fs::create_dir_all(sub.join("factory")).unwrap();
    std::fs::write(outside.join("secret"), "s").unwrap();
    std::fs::write(sub.join("factory/forge.toml"), "f").unwrap();
    let ws = Workspace::new(&f.root, &sub.join("factory"), &base.join("forge-data")).unwrap();
    for (cwd, factory) in [(&f.root, "sub/factory"), (&sub, "factory")] {
        std::fs::create_dir_all(cwd.join(".git")).unwrap();
        std::fs::write(cwd.join(".git/config"), "c").unwrap();
        std::os::unix::fs::symlink(&outside, cwd.join("away")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret"), cwd.join("link")).unwrap();
        for file in [
            "../outside/secret",
            "../../outside/secret",
            // These stay inside, from one folder or the other.
            "../project/in.txt",
            "../in.txt",
            &outside.join("secret").display().to_string(),
            "away/secret",
            "link",
            ".git/config",
            ".GIT/config",
            &f.root.join(".git/config").display().to_string(),
            &format!("{factory}/forge.toml"),
            &sub.join("factory/forge.toml").display().to_string(),
            "''",
        ] {
            for sign in ["<", ">", ">>", "2>", "2>>"] {
                let line = format!("touch ran.txt {sign} {file}");
                let refused = run_at(&ws, &line, cwd).await;
                let at = cwd.display();
                assert!(matches!(refused, Err(RunError::Path(_))), "{line} in {at}");
            }
        }
        // New files are refused where the ones that are there are.
        for file in ["away/new", ".git/new", &format!("{factory}/new")] {
            let refused = run_at(&ws, &format!("touch ran.txt > {file}"), cwd).await;
            assert!(matches!(refused, Err(RunError::Path(_))), "{file}");
        }
        // Refused as it's opened: the command doesn't start.
        let head = run_at(&ws, "touch ran.txt > HEAD", cwd).await.unwrap();
        assert!(head.output.contains("named HEAD"), "{}", head.output);
        assert!(!cwd.join("HEAD").exists());
        assert!(!cwd.join("ran.txt").exists(), "it ran");
        assert_eq!(held(&cwd.join(".git/config")), "c");
    }
    assert_eq!(held(&outside.join("secret")), "s");
    assert_eq!(held(&sub.join("factory/forge.toml")), "f");
    assert!(!outside.join("new").exists());
}

/// The folder a line was checked in can be swapped for a link that leads
/// out before it runs, or by a command of the line itself.
#[tokio::test]
async fn a_folder_swapped_for_a_link_leads_no_redirect_outside() {
    let f = fixture();
    let outside = f.root.parent().unwrap().join("outside");
    let sub = f.root.join("sub");
    std::os::unix::fs::symlink(&outside, &sub).unwrap();
    let refused = run_at(&f.ws, "echo x > new.txt", &sub).await;
    assert!(matches!(refused, Err(RunError::Path(_))), "{refused:?}");

    std::fs::remove_file(&sub).unwrap();
    std::fs::create_dir(&sub).unwrap();
    let line = format!(
        "sh -c 'mv ../sub ../was && ln -s {} {}' ; echo x > new.txt",
        outside.display(),
        sub.display()
    );
    let ran = run_at(&f.ws, &line, &sub).await.expect("it was checked");
    assert!(sub.is_symlink(), "swapped: {}", ran.output);
    assert!(
        ran.output.contains("is outside the workspace"),
        "{}",
        ran.output
    );
    assert!(!outside.join("new.txt").exists());
}
