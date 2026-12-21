//! First launch with no factory (spec §13.1): Forge asks which code the
//! bots work on and which folder the factory goes in, then has forged make
//! it. Nothing is made before `⏎` on the second. Whether a folder will do
//! is forged's to say; once the factory is there, `first_launch` goes on.

use super::app::{App, Connection, Effect, Focus, Request, Screen};
use super::composer::{Edit, Writing};
use forge::folders::{Here, id_of};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::PathBuf;

/// The two folders it asks for, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Project,
    Factory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Yours to write.
    Asking,
    /// forged is making it.
    Making,
    /// Made; it opens with the runtime's next try to connect.
    Made,
}

/// What Forge asks where there's no factory yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFactory {
    /// Your code's folder, as you write it; empty for none yet.
    pub project: Writing,
    /// The folder the factory goes in.
    pub factory: Writing,
    pub field: Field,
    pub stage: Stage,
    /// Why forged didn't make it, or why it isn't asked to yet.
    pub refused: Option<String>,
    /// The factory's folder as Forge suggests it: it follows your code's
    /// name until you write another.
    suggested: String,
    here: Here,
}

/// The factory to make, and the code to link to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub factory: PathBuf,
    pub project: Option<PathBuf>,
}

/// What came of a [`Plan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Made {
    All,
    /// The factory is there, but the code isn't linked, for this reason.
    Unlinked(String),
    /// There's no factory: what this field says won't do, for this reason.
    Refused(Field, String),
}

impl NewFactory {
    fn new(here: Here) -> Self {
        let project = here.checkout.as_ref().map(|top| here.written(top));
        let mut form = Self {
            project: project.unwrap_or_default().into(),
            factory: Writing::default(),
            field: Field::Project,
            stage: Stage::Asking,
            refused: None,
            suggested: String::new(),
            here,
        };
        form.suggest();
        form
    }

    /// Name the factory's folder after your code's, unless you named it.
    fn suggest(&mut self) {
        if self.factory.text() != self.suggested {
            return;
        }
        let project = self.project.text().trim();
        let named = (!project.is_empty()).then(|| id_of(&self.here.whole(project)));
        let name = named.flatten().unwrap_or_else(|| "my-factory".to_string());
        self.suggested = format!("~/factories/{name}");
        self.factory = self.suggested.clone().into();
    }

    fn edit(&mut self, edit: Edit) {
        match self.field {
            Field::Project => {
                self.project.edit(edit);
                self.suggest();
            }
            Field::Factory => self.factory.edit(edit),
        }
        self.refused = None;
    }

    fn switch(&mut self) {
        self.field = match self.field {
            Field::Project => Field::Factory,
            Field::Factory => Field::Project,
        };
    }

    /// The factory `⏎` on the last field asks for; none without a folder.
    fn plan(&self) -> Option<Plan> {
        let whole = |written: &Writing| {
            let written = written.text().trim();
            (!written.is_empty()).then(|| self.here.whole(written))
        };
        Some(Plan {
            factory: whole(&self.factory)?,
            project: whole(&self.project),
        })
    }
}

impl App {
    /// forged serves no factory, as it says on every try until there is
    /// one: what you've written stays.
    pub(super) fn no_factory(&mut self, here: Here) -> Vec<Effect> {
        self.connection = Connection::NoFactory;
        self.new_factory
            .get_or_insert_with(|| NewFactory::new(here));
        Vec::new()
    }

    /// The form, where it's on screen: in the chat, until you write a
    /// command there.
    pub fn new_factory_form(&self) -> Option<&NewFactory> {
        let shown = self.screen == Screen::Chat && self.composer.is_empty();
        self.new_factory.as_ref().filter(|_| shown)
    }

    /// Whether the screen you're on shows only what a factory has, and
    /// there's none: it says so, and there's nothing in it to step into.
    pub fn nothing_to_show(&self) -> bool {
        self.connection == Connection::NoFactory && self.screen.of_a_factory()
    }

    /// Whether a factory is being made. Until that's over its bots aren't
    /// suggested: forged may not know your code yet, which it reads first.
    pub(super) fn making_factory(&self) -> bool {
        let form = self.new_factory.as_ref();
        form.is_some_and(|form| form.stage == Stage::Making)
    }

    /// Close the form, unless forged is making what it asked for: a
    /// factory is open, or forged said why it serves none here.
    pub(super) fn close_new_factory(&mut self) {
        if !self.making_factory() {
            self.new_factory = None;
        }
    }

    pub(super) fn factory_made(&mut self, made: Made) -> Vec<Effect> {
        let Some(form) = self.new_factory.as_mut() else {
            return Vec::new();
        };
        match made {
            Made::Refused(field, why) => {
                form.stage = Stage::Asking;
                form.field = field;
                form.refused = Some(why.clone());
                // A factory opened meanwhile, made elsewhere: nothing is
                // left to ask, only to say.
                if matches!(self.connection, Connection::Connected { .. }) {
                    self.close_new_factory();
                    self.note(&format!("The factory you asked for wasn't made: {why}"));
                }
                return Vec::new();
            }
            Made::Unlinked(why) => {
                form.stage = Stage::Made;
                self.note(&format!(
                    "The factory is made, but your code isn't linked to it: {why}. \
                     /link-project links it."
                ));
            }
            Made::All => form.stage = Stage::Made,
        }
        if !matches!(self.connection, Connection::Connected { .. }) {
            return Vec::new();
        }
        self.close_new_factory();
        self.launch_offered = true;
        self.open_launch()
    }

    /// Text pasted into the field you're in, on one line; `false` if the
    /// form isn't taking any.
    pub(super) fn new_factory_pasted(&mut self, line: &str) -> bool {
        let asking = self.new_factory_form().map(|form| form.stage) == Some(Stage::Asking);
        let taken = asking && self.focus == Focus::Typing;
        if let Some(form) = self.new_factory.as_mut().filter(|_| taken) {
            line.trim().chars().for_each(|c| form.edit(Edit::Write(c)));
        }
        taken
    }

    pub(super) fn new_factory_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if key.code == KeyCode::Esc {
            self.focus = Focus::Navigating;
            return Vec::new();
        }
        let asking = |form: &&mut NewFactory| form.stage == Stage::Asking;
        let Some(form) = self.new_factory.as_mut().filter(asking) else {
            return Vec::new();
        };
        match (key.code, form.field) {
            (KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down, _)
            | (KeyCode::Enter, Field::Project) => form.switch(),
            (KeyCode::Enter, Field::Factory) => match form.plan() {
                Some(plan) => {
                    form.stage = Stage::Making;
                    form.refused = None;
                    return vec![Effect::Request(Request::NewFactory(plan))];
                }
                None => form.refused = Some("The factory needs a folder.".into()),
            },
            _ => {
                if let Some(edit) = Edit::of(key) {
                    form.edit(edit);
                }
            }
        }
        Vec::new()
    }
}

#[cfg(test)]
pub(super) mod tests;
