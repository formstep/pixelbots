//! The call that makes the first factory, with the folder its first
//! project works in. forged checks both; what you wrote is put into words
//! here, and an id is taken from each folder's name.

use crate::launch;
use crate::tui::new_factory::{Field, Made, Plan};
use forge::ClientError;
use forge::folders::{Here, id_of};
use forge::text::quoted;
use forge_proto::{FactorySummary, InitParams, NewFolder, code, method};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Make the factory of `plan`. It has a connection of its own: the TUI's
/// is for a factory it's subscribed to.
pub async fn make_factory(plan: Plan) -> Made {
    let refused = |why: String| Made::Refused(Field::Factory, why);
    // Off the threads that draw and answer: a folder may be on a disk
    // that's slow or gone.
    let looked = tokio::task::spawn_blocking(move || checked(&plan, &Here::now())).await;
    let params = match looked {
        Ok(Ok(params)) => params,
        Ok(Err((field, why))) => return Made::Refused(field, why),
        Err(e) => return refused(format!("looking at the folder failed: {e}")),
    };
    let client = match launch::connect().await {
        Ok(client) => client,
        Err(e) => return refused(format!("{e:#}")),
    };
    let made: Result<FactorySummary, _> = client.call(method::FACTORY_INIT, params).await;
    match made {
        Ok(_) => Made::All,
        Err(ClientError::Rpc(e)) if e.code == code::INVALID_FOLDER => {
            Made::Refused(Field::Project, ClientError::Rpc(e).to_string())
        }
        Err(e) => refused(e.to_string()),
    }
}

/// What to ask forged for, or the field that won't do and why, in words
/// rather than the system's.
fn checked(plan: &Plan, here: &Here) -> Result<InitParams, (Field, String)> {
    let code = plan.project.as_deref().map(|folder| code_in(folder, here));
    let folder = code.transpose().map_err(|why| (Field::Project, why))?;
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
    let id = id_of(&plan.factory).ok_or_else(|| {
        let why = "The folder's name needs a letter: the factory is named after it.";
        (Field::Factory, why.to_string())
    })?;
    Ok(InitParams {
        name: id.clone(),
        id,
        path: plan.factory.display().to_string(),
        model: None,
        folder,
        bots: Vec::new(),
    })
}

/// The folder with your code, linked by its name.
fn code_in(folder: &Path, here: &Here) -> Result<NewFolder, String> {
    let path = found(folder, here)?;
    let name =
        id_of(folder).ok_or("The folder's name needs a letter: Forge links it by that name.")?;
    Ok(NewFolder {
        name,
        path: path.display().to_string(),
    })
}

/// Where `folder` really is, or why it can't be linked.
fn found(folder: &Path, here: &Here) -> Result<PathBuf, String> {
    let written = here.written(folder);
    let path = folder.canonicalize().map_err(|e| match e.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => format!("There's no folder {written}."),
        why => format!("{written} can't be opened: {why}."),
    })?;
    if !path.is_dir() {
        return Err(format!("{written} is a file, not a folder."));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// A home folder with a `shop` in it.
    fn home() -> (tempfile::TempDir, Here) {
        let dir = tempfile::tempdir().expect("a folder");
        let home = dir.path().canonicalize().expect("its real path");
        std::fs::create_dir(home.join("shop")).expect("a project");
        let here = Here {
            folder: home.clone(),
            home: Some(home),
            checkout: None,
        };
        (dir, here)
    }

    fn plan(here: &Here, factory: &str, project: Option<&str>) -> Plan {
        Plan {
            factory: here.folder.join(factory),
            project: project.map(|project| here.folder.join(project)),
        }
    }

    #[test]
    fn a_factory_is_asked_for_with_your_codes_folder_by_its_name() {
        let (_dir, here) = home();
        symlink(here.folder.join("shop"), here.folder.join("Web App")).expect("a link");
        let asked = checked(&plan(&here, "f/Shop", Some("Web App")), &here).expect("it will do");
        assert_eq!((asked.id.as_str(), asked.name.as_str()), ("shop", "shop"));
        let code = NewFolder {
            name: "web-app".into(),
            path: here.folder.join("shop").display().to_string(),
        };
        assert_eq!(asked.folder, Some(code), "where it really is");
        assert!(!here.folder.join("f").exists(), "forged makes it");
        let later = checked(&plan(&here, "f", None), &here).expect("it will do");
        assert_eq!(later.folder, None, "no code to link yet");
    }

    #[test]
    fn a_folder_that_wont_do_is_told_in_its_field_before_a_factory_is_made() {
        let (_dir, here) = home();
        let home = &here.folder;
        std::fs::write(home.join("notes"), "").expect("a file");
        std::fs::create_dir(home.join("2048")).expect("a folder");
        let shut = home.join("shut");
        std::fs::create_dir(&shut).expect("a folder");
        let mode = |mode| std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&shut, mode(0)).expect("shut");
        for (wrong, why) in [
            ("shpo", "There's no folder ~/shpo."),
            ("notes/shop", "There's no folder ~/notes/shop."),
            ("notes", "~/notes is a file, not a folder."),
            (
                "shut/shop",
                "~/shut/shop can't be opened: permission denied.",
            ),
            (
                "2048",
                "The folder's name needs a letter: Forge links it by that name.",
            ),
        ] {
            let refused = checked(&plan(&here, "f", Some(wrong)), &here);
            assert_eq!(refused, Err((Field::Project, why.to_string())));
        }
        std::fs::set_permissions(&shut, mode(0o700)).expect("open again");

        let (field, _) = checked(&plan(&here, "2048", None), &here).expect_err("no letter");
        assert_eq!(field, Field::Factory);
        let shop = home.join("shop");
        std::fs::write(shop.join("forge.toml"), "").expect("a factory");
        let (field, why) = checked(&plan(&here, "shop", None), &here).expect_err("one is there");
        assert_eq!(field, Field::Factory);
        let command = format!("`forge factory register {}`", shop.display());
        assert!(why.contains(&command), "{why}");
    }
}
