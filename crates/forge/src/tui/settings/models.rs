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

#[derive(Debug, Clone)]
pub struct Form {
    pub draft: Choice,
    pub codex: String,
    pub claude: String,
    pub at: usize,
    pub saving: bool,
    pub error: Option<String>,
}

impl Form {
    fn new(choice: Choice) -> Self {
        let mut form = Self {
            draft: choice.clone(),
            codex: "gpt-6.1-sol".into(),
            claude: "opus".into(),
            at: 0,
            saving: false,
            error: None,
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

    pub fn save_at(&self) -> usize {
        3 + self.models().len()
    }
    pub fn cancel_at(&self) -> usize {
        self.save_at() + 1
    }
    pub fn defaults_at(&self) -> usize {
        self.save_at() - 1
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
        self.settings.models.generation += 1;
        let models = &mut self.settings.models;
        models.status = Status::Loading;
        models.form = None;
        models.saved = false;
        let call = Call {
            generation: models.generation,
            action: Action::Read,
        };
        models.pending = Some(call.clone());
        Effect::Request(Request::Models(call))
    }

    pub(in crate::tui) fn models_told(&mut self, call: Call, reply: Reply) -> Vec<Effect> {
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
        let models = &mut self.settings.models;
        let Some(form) = &mut models.form else {
            return Vec::new();
        };
        if form.saving {
            return Vec::new();
        }
        let last = form.cancel_at();
        match key.code {
            KeyCode::Esc => models.form = None,
            KeyCode::Up => form.at = form.at.saturating_sub(1),
            KeyCode::Down => form.at = (form.at + 1).min(last),
            KeyCode::Tab => {
                form.at = match form.at {
                    0..=1 => 2,
                    n if n < form.defaults_at() => form.defaults_at(),
                    n if n == form.defaults_at() => form.save_at(),
                    n if n == form.save_at() => last,
                    _ => 0,
                }
            }
            KeyCode::BackTab => {
                form.at = match form.at {
                    0..=1 => last,
                    n if n < form.defaults_at() => 0,
                    n if n == form.defaults_at() => 2,
                    n if n == form.save_at() => form.defaults_at(),
                    _ => form.save_at(),
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if form.at == last {
                    models.form = None;
                    return Vec::new();
                }
                if form.at == form.save_at() {
                    if key.code != KeyCode::Enter
                        || !matches!(&models.status, Status::Ready(current) if *current != form.draft)
                    {
                        return Vec::new();
                    }
                    form.saving = true;
                    form.error = None;
                    models.generation += 1;
                    let call = Call {
                        generation: models.generation,
                        action: Action::Save(form.draft.clone()),
                    };
                    models.pending = Some(call.clone());
                    return vec![Effect::Request(Request::Models(call))];
                }
                form.error = None;
                if form.at == 0 {
                    form.draft = Choice::Codex(form.codex.clone());
                } else if form.at == 1 {
                    form.draft = Choice::Claude(form.claude.clone());
                } else if form.at == form.defaults_at() {
                    form.draft = Choice::Defaults;
                } else if let Some(model) = form.models().get(form.at - 2) {
                    if matches!(form.draft, Choice::Claude(_)) {
                        form.claude.clone_from(model);
                        form.draft = Choice::Claude(model.clone());
                    } else {
                        form.codex.clone_from(model);
                        form.draft = Choice::Codex(model.clone());
                    }
                }
            }
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
