//! Factory model defaults, read only through preview and written only by an
//! explicit save. Session configuration and per-bot configuration are not owned here.

use crate::tui::app::{App, Effect, Request};
use forge_proto::PostPreview;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Defaults,
    Codex(String),
    Claude(String),
}

impl Choice {
    pub fn command(&self) -> String {
        match self {
            Self::Defaults => ":model default".into(),
            Self::Codex(model) => format!(":model codex {model}"),
            Self::Claude(model) => format!(":model claude {model}"),
        }
    }

    fn read(preview: &PostPreview) -> Result<Self, String> {
        if !preview.runs.is_empty() {
            return Err("this Mac doesn't support model settings".into());
        }
        let note = preview.note.as_deref().unwrap_or("");
        if note == ":model default" {
            return Ok(Self::Defaults);
        }
        for (prefix, codex) in [(":model codex ", true), (":model claude ", false)] {
            if let Some(model) = note.strip_prefix(prefix)
                && !model.is_empty()
                && !model.chars().any(char::is_whitespace)
                && !model.chars().any(char::is_control)
            {
                return Ok(if codex {
                    Self::Codex(model.into())
                } else {
                    Self::Claude(model.into())
                });
            }
        }
        Err("this Mac doesn't support model settings".into())
    }

    pub fn labels(&self) -> (&str, &str) {
        match self {
            Self::Defaults => ("factory defaults", "factory defaults"),
            Self::Codex(model) => ("Codex", model),
            Self::Claude(model) => ("Claude Code", model),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub generation: u64,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Read,
    Save(Choice),
}

#[derive(Debug, Clone)]
pub enum Reply {
    Read(Result<PostPreview, String>),
    Saved(Result<(), String>),
    Unavailable(String),
}

#[derive(Debug, Clone, Default)]
pub enum Status {
    #[default]
    Loading,
    Ready(Choice),
    Unavailable(String),
    Unsupported(String),
}

/// Focus identifies the control, never a row that may change with the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    Codex,
    Claude,
    Model(String),
    Defaults,
    Save,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct Form {
    pub draft: Choice,
    pub codex: String,
    pub claude: String,
    pub at: Control,
    pub saving: bool,
    pub error: Option<String>,
    pub choices_top: usize,
    pub error_top: usize,
}

impl Form {
    fn new(choice: Choice) -> Self {
        let mut form = Self {
            draft: choice.clone(),
            codex: "gpt-6.1-sol".into(),
            claude: "opus".into(),
            at: Control::Codex,
            saving: false,
            error: None,
            choices_top: 0,
            error_top: 0,
        };
        match choice {
            Choice::Codex(model) => form.codex = model,
            Choice::Claude(model) => form.claude = model,
            Choice::Defaults => {}
        }
        form
    }

    pub fn models(&self) -> Vec<String> {
        let (known, selected): (&[&str], &str) = match &self.draft {
            Choice::Claude(_) => (&["opus", "sonnet", "haiku"], &self.claude),
            _ => (
                &["gpt-6.1-sol", "gpt-6.1-terra", "gpt-6.3-astra"],
                &self.codex,
            ),
        };
        let mut models: Vec<String> = known.iter().map(|m| (*m).into()).collect();
        if !known.contains(&selected) {
            models.push(selected.into());
        }
        models
    }

    pub fn controls(&self) -> Vec<Control> {
        let mut controls = vec![Control::Codex, Control::Claude];
        if self.draft != Choice::Defaults {
            controls.extend(self.models().into_iter().map(Control::Model));
        }
        controls.extend([Control::Defaults, Control::Save, Control::Cancel]);
        controls
    }

    fn step(&mut self, down: bool) {
        let controls = self.controls();
        let at = controls
            .iter()
            .position(|control| *control == self.at)
            .unwrap_or(0);
        let next = if down {
            (at + 1).min(controls.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.at = controls[next].clone();
    }

    fn group(&mut self, forward: bool) {
        let first_model = || {
            if self.draft == Choice::Defaults {
                Control::Defaults
            } else {
                Control::Model(self.models()[0].clone())
            }
        };
        self.at = match (&self.at, forward) {
            (Control::Codex | Control::Claude, true) => first_model(),
            (Control::Codex | Control::Claude, false) | (Control::Save, true) => Control::Cancel,
            (Control::Model(_), true) | (Control::Save, false) => Control::Defaults,
            (Control::Model(_), false) | (Control::Cancel, true) => Control::Codex,
            (Control::Defaults, true) | (Control::Cancel, false) => Control::Save,
            (Control::Defaults, false) => match first_model() {
                Control::Defaults => Control::Codex,
                control => control,
            },
        };
    }
}

#[derive(Debug, Clone, Default)]
pub struct Models {
    pub status: Status,
    pub form: Option<Form>,
    pub saved: bool,
    generation: u64,
    pending: Option<Call>,
}

impl Models {
    pub(in crate::tui) fn invalidate(&mut self) {
        self.generation += 1;
        self.pending = None;
        self.status = Status::Loading;
        self.form = None;
        self.saved = false;
    }
}

impl App {
    pub(in crate::tui) fn load_models(&mut self) -> Effect {
        self.keep_line_shown(|app| app.settings.models.invalidate());
        let models = &mut self.settings.models;
        let call = Call {
            generation: models.generation,
            action: Action::Read,
        };
        models.pending = Some(call.clone());
        Effect::Request(Request::Models(call))
    }

    pub(in crate::tui) fn models_told(&mut self, call: Call, reply: Reply) -> Vec<Effect> {
        self.keep_line_shown(|app| app.take_models(call, reply))
    }

    fn take_models(&mut self, call: Call, reply: Reply) -> Vec<Effect> {
        let models = &mut self.settings.models;
        if models.pending.as_ref() != Some(&call) {
            return Vec::new();
        }
        models.pending = None;
        match (call.action, reply) {
            (_, Reply::Unavailable(why)) => {
                models.form = None;
                models.status = Status::Unavailable(forge::text::clean(&why));
            }
            (Action::Read, Reply::Read(answer)) => {
                models.status = match answer {
                    Ok(preview) => match Choice::read(&preview) {
                        Ok(choice) => Status::Ready(choice),
                        Err(why) => Status::Unsupported(why),
                    },
                    Err(why) => Status::Unavailable(forge::text::clean(&why)),
                };
            }
            (Action::Save(_), Reply::Saved(Ok(()))) => {
                let effect = self.load_models();
                self.settings.models.saved = true;
                return vec![effect];
            }
            (Action::Save(_), Reply::Saved(Err(why))) => {
                if let Some(form) = &mut models.form {
                    form.saving = false;
                    form.error = Some(forge::text::clean(&why));
                    form.error_top = 0;
                }
            }
            _ => {}
        }
        Vec::new()
    }

    pub(in crate::tui) fn open_models(&mut self) -> Vec<Effect> {
        if let Status::Ready(choice) = &self.settings.models.status {
            self.settings.models.form = Some(Form::new(choice.clone()));
            Vec::new()
        } else if matches!(self.settings.models.status, Status::Unavailable(_)) {
            vec![self.load_models()]
        } else {
            Vec::new()
        }
    }

    pub(in crate::tui) fn models_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if crate::tui::keys::held(key) {
            return Vec::new();
        }
        if matches!(key.code, KeyCode::PageUp | KeyCode::PageDown) {
            crate::tui::view::scroll_model_error(self, key.code == KeyCode::PageDown);
            return Vec::new();
        }
        let models = &mut self.settings.models;
        let Some(form) = &mut models.form else {
            return Vec::new();
        };
        if form.saving {
            return Vec::new();
        }
        match key.code {
            KeyCode::Esc => models.form = None,
            KeyCode::Up => form.step(false),
            KeyCode::Down => form.step(true),
            KeyCode::Tab => form.group(true),
            KeyCode::BackTab => form.group(false),
            KeyCode::Enter | KeyCode::Char(' ') => match form.at.clone() {
                Control::Cancel => models.form = None,
                Control::Save => {
                    if key.code != KeyCode::Enter
                        || !matches!(&models.status, Status::Ready(current) if *current != form.draft)
                    {
                        return Vec::new();
                    }
                    form.saving = true;
                    form.error = None;
                    form.error_top = 0;
                    models.generation += 1;
                    let call = Call {
                        generation: models.generation,
                        action: Action::Save(form.draft.clone()),
                    };
                    models.pending = Some(call.clone());
                    return vec![Effect::Request(Request::Models(call))];
                }
                Control::Codex => form.draft = Choice::Codex(form.codex.clone()),
                Control::Claude => form.draft = Choice::Claude(form.claude.clone()),
                Control::Defaults => form.draft = Choice::Defaults,
                Control::Model(model) => {
                    if matches!(form.draft, Choice::Claude(_)) {
                        form.claude.clone_from(&model);
                        form.draft = Choice::Claude(model);
                    } else {
                        form.codex.clone_from(&model);
                        form.draft = Choice::Codex(model);
                    }
                }
            },
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
