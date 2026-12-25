use super::*;
use crate::testing::store;

fn slug(name: &str) -> Slug {
    Slug::new(name).expect(name)
}

fn new(name: &str) -> NewProject {
    NewProject {
        name: slug(name),
        about: format!("What {name} is about."),
        folder: Some(slug("code")),
        columns: None,
        bots: vec![slug("developer")],
    }
}

const PROSPECTS: &str = "Found=backlog,Draft it=ready,To send=in_progress,Customer=done";

#[tokio::test]
async fn a_project_is_kept_as_it_was_made_and_changed() {
    let (_dir, store) = store().await;
    let own: Columns = PROSPECTS.parse().expect("columns");
    let columns = own.clone();
    let (made, events) = store
        .write(7, move |tx| {
            let new = NewProject {
                columns: Some(columns),
                ..new("export")
            };
            make(tx, &new)
        })
        .await
        .expect("made");
    assert_eq!(
        (made.columns(), made.main, made.created_at),
        (&own, false, 7)
    );
    assert_eq!(events[0].kind, "project.made");
    let read = store.read(all).await.expect("read");
    assert_eq!(read.get("export"), Some(&made));
    assert_eq!(read.columns("export"), &own);
    assert_eq!(read.main().name.as_str(), "shop", "still the one there was");

    // Only what's given changes, and the five are no columns of its own.
    let (changed, events) = store
        .write(8, |tx| {
            let five = Change {
                columns: Some(Columns::five().clone()),
                folder: Some(Set::Clear),
                ..Change::default()
            };
            change(tx, &slug("export"), &five)
        })
        .await
        .expect("changed");
    let expected = Project {
        own_columns: None,
        folder: None,
        ..made
    };
    assert_eq!(changed, expected);
    assert_eq!(events[0].kind, "project.changed");
    let same = store.write(9, |tx| change(tx, &slug("export"), &Change::default()));
    let ((), events) = same.await.map(|(_, e)| ((), e)).expect("as it is");
    assert!(events.is_empty(), "nothing changed: {events:?}");
}

/// Whether there's a project is the store's to say, as of a card: the row a
/// channel of before left is none.
#[tokio::test]
async fn a_project_has_its_chat_from_when_it_is_made() {
    let (_dir, store) = store().await;
    let ((before, after), events) = store
        .write(1, |tx| {
            channels::ensure(tx, "export", "factory")?;
            channels::ensure(tx, "retro", "factory")?;
            let before = all(tx.conn())?;
            make(tx, &new("export"))?;
            make(tx, &new("web"))?;
            Ok((before, all(tx.conn())?))
        })
        .await
        .expect("made");
    assert_eq!(before.chat("export"), None);
    let developer = [slug("developer")];
    for (place, chat) in [
        ("all", Some(Chat::Lead)),
        ("export", Some(Chat::Project(&developer))),
        ("web", Some(Chat::Project(&developer))),
        ("shop", Some(Chat::Project(&[]))),
        ("@qa", Some(Chat::Bot("qa"))),
        ("retro", None),
        ("#1", None),
        ("../x", None),
    ] {
        assert_eq!(after.chat(place), chat, "{place}");
    }
    let there = store.read(|c| channels::exists(c, "web")).await;
    assert!(there.expect("read"), "what's written there is kept");
    let made: Vec<_> = events.iter().skip(2).map(|e| e.kind.as_str()).collect();
    assert_eq!(made, ["project.made"; 2], "one event says each");
}

#[tokio::test]
async fn a_name_is_taken_once_and_only_a_project_there_is_changes() {
    let (_dir, store) = store().await;
    let taken = store.write(1, |tx| make(tx, &new("shop"))).await;
    let taken = taken.expect_err("the main one's").to_string();
    assert_eq!(taken, "there's a project `shop` already");
    let gone = store
        .write(1, |tx| change(tx, &slug("export"), &Change::default()))
        .await;
    assert!(matches!(gone, Err(StoreError::NotFound(_))), "{gone:?}");
}

#[tokio::test]
async fn the_projects_of_a_folder_are_the_oldest_first() {
    let (_dir, store) = store().await;
    let (projects, _) = store
        .write(5, |tx| {
            for (name, at) in [("web", 9), ("admin", 8), ("zeta", 7)] {
                insert(tx, &new(name), false, at)?;
            }
            all(tx.conn())
        })
        .await
        .expect("made");
    let code = slug("code");
    let there = projects.in_folder(&code);
    let names: Vec<&str> = there.map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["zeta", "admin", "web"]);
}

/// The database keeps it so, whatever writes to it.
#[tokio::test]
async fn there_is_never_a_second_main_project() {
    let (_dir, store) = store().await;
    let second = store.write(1, |tx| insert(tx, &new("other"), true, 1));
    second.await.expect_err("a second one");
    // Settling a store that has one changes nothing.
    let ((), events) = store
        .write(2, |tx| settle(tx, &slug("other"), None, &Before::default()))
        .await
        .expect("as it is");
    assert!(events.is_empty(), "{events:?}");
}
