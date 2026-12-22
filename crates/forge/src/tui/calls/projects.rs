//! The calls that make the first factory and link the code its bots work
//! on. forged checks each folder; here an id is taken from its name.

use crate::launch;
use crate::tui::app::Msg;
use crate::tui::new_factory::{Field, Made, Plan};
use forge::folders::{Here, id_of};
use forge::text::{clean, quoted};
use forge::{Client, ClientError};
use forge_proto::{
    FactoryParams, FactorySummary, InitParams, ProjectInfo, ProjectLinkParams, method,
};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Make the factory of `plan` and link its project. It has a connection of
/// its own: the TUI's is for a factory it's subscribed to.
pub async fn make_factory(plan: Plan) -> Made {
    let refused = |why: String| Made::Refused(Field::Factory, why);
    let to_check = plan.clone();
    let id = match on_disk(move || checked(&to_check, &Here::now())).await {
        Ok(Ok(id)) => id,
        Ok(Err((field, why))) => return Made::Refused(field, why),
        Err(why) => return refused(why),
    };
    let client = match launch::connect().await {
        Ok(client) => client,
        Err(e) => return refused(format!("{e:#}")),
    };
    let params = InitParams {
        name: id.clone(),
        id,
        path: plan.factory.display().to_string(),
        model: None,
    };
    let made: Result<FactorySummary, _> = client.call(method::FACTORY_INIT, params).await;
    let factory = match made {
        Ok(factory) => factory.id,
        Err(e) => return refused(e.to_string()),
    };
    let Some(project) = plan.project else {
        return Made::All;
    };
    match link(&client, Some(factory), &project).await {
        Ok(_) => Made::All,
        Err(why) => Made::Unlinked(why),
    }
}

/// Make project `id` the default on this Mac, or say why it isn't.
pub async fn made_default(client: &Client, factory: Option<String>, id: String) -> Msg {
    let made = crate::cmd::projects::make_default(client, factory, id).await;
    Msg::DefaultProject(made.map_err(|e| clean(&e.to_string())))
}

/// What `look` finds on disk, off the threads that draw and answer: a
/// folder may be on a disk that's slow or gone.
async fn on_disk<T: Send + 'static>(
    look: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let looked = tokio::task::spawn_blocking(look).await;
    looked.map_err(|e| format!("looking at the folder failed: {e}"))
}

/// The factory's id, or the field that won't do and why. Said before the
/// factory is made: after, it would be one more thing to put right.
fn checked(plan: &Plan, here: &Here) -> Result<String, (Field, String)> {
    if let Some(missing) = plan.project.as_deref().filter(|folder| !folder.is_dir()) {
        let folder = here.written(missing);
        return Err((Field::Project, format!("There's no folder {folder}.")));
    }
    // What its files let bots do comes with it, so it's opened by name
    // rather than taken for a new one.
    if plan.factory.join("forge.toml").exists() {
        let why = format!(
            "There's a factory in {} already. To open it, run `forge factory register {}` in a \
             terminal; for a new one, name another folder.",
            here.written(&plan.factory),
            quoted(&plan.factory.display().to_string())
        );
        return Err((Field::Factory, why));
    }
    id_of(&plan.factory).ok_or_else(|| {
        let why = "The folder's name needs a letter: the factory is named after it.";
        (Field::Factory, why.to_string())
    })
}

/// `/link-project`: what forged linked, or why it didn't.
pub async fn linked(client: &Client, factory: Option<String>, folder: &Path) -> Msg {
    match link(client, factory, folder).await {
        Ok(p) => {
            let path = p.path.clone();
            let written = on_disk(move || Here::now().written(Path::new(&path))).await;
            let folder = written.unwrap_or(p.path);
            Msg::Note(format!("Bots can work on {} now, in {folder}.", p.id))
        }
        Err(why) => Msg::NotLinked(why),
    }
}

/// Link the project in `folder`, named after it. A name that's another
/// folder's already is refused: linking it would move that project.
async fn link(
    client: &Client,
    factory: Option<String>,
    folder: &Path,
) -> Result<ProjectInfo, String> {
    let project =
        id_of(folder).ok_or("its name needs a letter, as the project is named after it")?;
    let said = |e: ClientError| e.to_string();
    let params = FactoryParams {
        factory: factory.clone(),
    };
    let projects: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, params)
        .await
        .map_err(said)?;
    let written = folder.to_path_buf();
    let path = on_disk(move || found(&written, &Here::now())).await??;
    if let Some(why) = taken(&projects, &project, &path) {
        return Err(why);
    }
    let params = ProjectLinkParams {
        factory,
        project,
        path: path.display().to_string(),
    };
    client
        .call(method::PROJECT_LINK, params)
        .await
        .map_err(said)
}

/// Where `folder` really is; or why it can't be linked, in words rather
/// than the system's.
fn found(folder: &Path, here: &Here) -> Result<PathBuf, String> {
    let written = here.written(folder);
    let path = folder.canonicalize().map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => format!("there's no folder {written}"),
        why => format!("{written} can't be opened: {why}"),
    })?;
    if !path.is_dir() {
        return Err(format!("{written} is a file, not a folder"));
    }
    Ok(path)
}

/// Why `project` can't name the folder at `path`: it's another's already.
fn taken(projects: &[ProjectInfo], project: &str, path: &Path) -> Option<String> {
    let other = projects
        .iter()
        .find(|p| p.id == project && Path::new(&p.path) != path)?;
    Some(format!(
        "there's a project {project} already, in {}; `forge project link <another name> {}` in a \
         terminal links this one beside it",
        other.path,
        quoted(&path.display().to_string())
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn a_folder_that_wont_do_is_told_before_a_factory_is_made() {
        let dir = tempfile::tempdir().expect("a folder");
        let here = Here {
            folder: dir.path().into(),
            home: Some(dir.path().into()),
            checkout: None,
        };
        let shop = dir.path().join("shop");
        std::fs::create_dir(&shop).expect("a project");
        let plan = |factory: &str, project: &str| Plan {
            factory: dir.path().join(factory),
            project: Some(dir.path().join(project)),
        };
        assert_eq!(checked(&plan("f/Shop", "shop"), &here), Ok("shop".into()));
        assert!(!dir.path().join("f").exists(), "forged makes it");

        let missing = (Field::Project, "There's no folder ~/shpo.".to_string());
        assert_eq!(checked(&plan("f", "shpo"), &here), Err(missing));
        let (field, _) = checked(&plan("2048", "shop"), &here).expect_err("no letter");
        assert_eq!(field, Field::Factory);

        std::fs::write(shop.join("forge.toml"), "").expect("a factory");
        let (field, why) = checked(&plan("shop", "shop"), &here).expect_err("one is there");
        assert_eq!(field, Field::Factory);
        let command = format!("`forge factory register {}`", shop.display());
        assert!(why.contains(&command), "{why}");
    }

    #[test]
    fn a_folder_to_link_is_found_or_refused_in_words() {
        let dir = tempfile::tempdir().expect("a folder");
        let home = dir.path().canonicalize().expect("its real path");
        let here = Here {
            folder: home.clone(),
            home: Some(home.clone()),
            checkout: None,
        };
        let shop = home.join("shop");
        std::fs::create_dir(&shop).expect("a project");
        std::fs::write(home.join("notes"), "").expect("a file");
        symlink(&shop, home.join("link")).expect("a link");
        assert_eq!(found(&shop, &here), Ok(shop.clone()));
        assert_eq!(found(&home.join("link"), &here), Ok(shop.clone()));

        let shut = home.join("shut");
        std::fs::create_dir(&shut).expect("a folder");
        let mode = |mode| std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&shut, mode(0)).expect("shut");
        for (wrong, why) in [
            ("shpo", "there's no folder ~/shpo"),
            ("notes/shop", "there's no folder ~/notes/shop"),
            ("notes", "~/notes is a file, not a folder"),
            (
                "shut/shop",
                "~/shut/shop can't be opened: permission denied",
            ),
        ] {
            assert_eq!(found(&home.join(wrong), &here), Err(why.to_string()));
        }
        std::fs::set_permissions(&shut, mode(0o700)).expect("open again");
    }

    #[test]
    fn a_name_thats_another_folders_isnt_moved_to_this_one() {
        let linked: Vec<ProjectInfo> = serde_json::from_value(serde_json::json!([
            {"id": "shop", "path": "/code/shop", "default": true}
        ]))
        .expect("a project");
        assert_eq!(taken(&linked, "shop", Path::new("/code/shop")), None);
        assert_eq!(taken(&linked, "docs", Path::new("/old/shop")), None);
        let why = taken(&linked, "shop", Path::new("/old/shop")).expect("another's");
        assert!(why.contains("already, in /code/shop"), "{why}");
    }
}
