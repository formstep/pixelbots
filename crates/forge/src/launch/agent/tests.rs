//! The login item against a launchd that acts as macOS's was seen to
//! (27.2, 2026-12-22): `bootout` answers at once, and until the job has
//! ended `bootstrap` fails and `kickstart` says yes and starts nothing.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// What launchd has of the job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    None,
    Running,
    /// Booted out, and gone after being asked about this many times more.
    Stopping(u32),
}

/// A launchd that keeps what it was asked.
struct Mac {
    job: Job,
    /// How many looks a booted out job stays for.
    stops_in: u32,
    asked: Vec<String>,
}

impl Mac {
    fn answer(&mut self, args: &[&str]) -> anyhow::Result<()> {
        let verb = args[0];
        if verb != "print" {
            self.asked.push(verb.to_string());
        }
        match (verb, self.job) {
            ("print", Job::Stopping(0)) => {
                self.job = Job::None;
                bail!("Bad request.")
            }
            ("print", Job::Stopping(looks)) => self.job = Job::Stopping(looks - 1),
            ("print" | "kickstart", Job::Running) | ("kickstart", Job::Stopping(_)) => {}
            ("bootstrap", Job::None) => self.job = Job::Running,
            ("bootstrap", _) => bail!("Bootstrap failed: 5: Input/output error"),
            ("bootout", Job::Running) => self.job = Job::Stopping(self.stops_in),
            (_, Job::None) => bail!("Could not find service"),
            other => panic!("{other:?}"),
        }
        Ok(())
    }
}

/// A login item in a folder of its own, with launchd having `job`.
struct Setup {
    agent: Agent,
    mac: Rc<RefCell<Mac>>,
    dir: tempfile::TempDir,
}

fn setup(job: Job) -> Setup {
    let dir = tempfile::tempdir().expect("a folder");
    let forged = dir.path().join("forged");
    std::fs::write(&forged, "").expect("a forged");
    let mac = Rc::new(RefCell::new(Mac {
        job,
        stops_in: 2,
        asked: Vec::new(),
    }));
    let launchd = Rc::clone(&mac);
    let agent = Agent {
        launchctl: Box::new(move |args| launchd.borrow_mut().answer(args)),
        plist: dir.path().join("LaunchAgents/forged.plist"),
        log: dir.path().join("logs/forged.log"),
        forged: Some(forged),
    };
    Setup { agent, mac, dir }
}

impl Setup {
    /// The forged the plist starts.
    fn starts(&self) -> Option<PathBuf> {
        program(&std::fs::read_to_string(&self.agent.plist).ok()?)
    }

    fn job(&self) -> Job {
        self.mac.borrow().job
    }

    /// What launchd was asked to do since the last look.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.mac.borrow_mut().asked)
    }
}

#[test]
fn the_first_start_installs_it() {
    let s = setup(Job::None);
    s.agent.start().expect("started");
    assert_eq!(s.job(), Job::Running);
    assert_eq!(s.starts(), s.agent.forged);
}

#[test]
fn a_stopped_forged_starts_again() {
    let s = setup(Job::None);
    s.agent.install().expect("installed");
    s.agent.stop().expect("stopped");
    assert_eq!(s.job(), Job::None, "it waits until forged has ended");
    s.agent.start().expect("started");
    assert_eq!(s.job(), Job::Running);
}

/// One that launchd has is only woken: it may be waiting out a crash.
#[test]
fn a_loaded_forged_is_woken_not_loaded_again() {
    let s = setup(Job::None);
    s.agent.install().expect("installed");
    s.asked();
    s.agent.start().expect("started");
    assert_eq!(s.asked(), ["kickstart"]);
}

/// forged asked to start while it still stops is loaded once it's gone.
#[test]
fn a_forged_that_is_stopping_is_loaded_once_it_is_gone() {
    let s = setup(Job::None);
    s.agent.install().expect("installed");
    s.mac.borrow_mut().job = Job::Stopping(1);
    s.agent.start().expect("asked");
    assert_eq!(s.job(), Job::Stopping(0), "nothing starts yet");
    s.agent.start().expect("asked again");
    assert_eq!(s.job(), Job::Running);
}

#[test]
fn installing_over_a_running_forged_waits_for_it_to_end() {
    let s = setup(Job::Running);
    s.agent.install().expect("installed");
    assert_eq!(s.asked(), ["bootout", "bootstrap"]);
    assert_eq!(s.job(), Job::Running);
}

/// Built elsewhere, or cleaned away: launchd would try a forged that isn't
/// there, for ever.
#[test]
fn a_login_item_whose_forged_is_gone_starts_the_one_beside_forge() {
    let mut s = setup(Job::None);
    let new = s.agent.forged.replace(s.dir.path().join("old"));
    s.agent.install().expect("installed");
    s.agent.forged = new;
    s.agent.start().expect("started");
    assert_eq!(s.starts(), s.agent.forged);
    assert_eq!(s.job(), Job::Running);
}

/// Another forge, such as one you build to try, leaves the login item with
/// the forged it has.
#[test]
fn another_forge_leaves_the_login_item_its_forged() {
    let mut s = setup(Job::None);
    s.agent.install().expect("installed");
    let installed = s.starts();
    s.agent.stop().expect("stopped");
    s.agent.forged = Some(s.dir.path().join("another"));
    s.agent.start().expect("started");
    assert_eq!(s.starts(), installed);
}

#[test]
fn uninstalling_ends_it_and_takes_the_plist() {
    let s = setup(Job::None);
    s.agent.install().expect("installed");
    s.agent.uninstall().expect("uninstalled");
    assert_eq!(s.job(), Job::None);
    assert!(!s.agent.plist.exists());
    s.agent.uninstall().expect("nothing left to do");
}

#[test]
fn a_forged_that_cant_be_found_installs_nothing() {
    let mut s = setup(Job::Running);
    s.agent.forged = None;
    let why = s.agent.install().expect_err("no forged").to_string();
    assert_eq!(why, NO_FORGED);
    assert!(!s.agent.plist.exists() && s.job() == Job::Running);
}

#[test]
fn the_plist_escapes_paths_and_keeps_the_daemon_alive() {
    let forged = Path::new("/Users/a&b/<x>/&lt;/forged");
    let xml = plist_xml(forged, Path::new("/tmp/<log>"));
    assert!(xml.contains("<string>/Users/a&amp;b/&lt;x&gt;/&amp;lt;/forged</string>"));
    assert!(xml.contains("<string>/tmp/&lt;log&gt;</string>"));
    assert!(xml.contains("<key>KeepAlive</key>\n  <true/>"));
    assert!(xml.contains("<key>ExitTimeOut</key>\n  <integer>120</integer>"));
    assert!(xml.contains(&format!("<string>{LABEL}</string>")));
    assert_eq!(program(&xml).as_deref(), Some(forged), "read back");
}
