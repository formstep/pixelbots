//! What opens a form, what its keys and the mouse do in it, and what comes
//! of sending it.

use super::{Answered, BREAK, Field, Filled, Fills, Form, Last, Line, Refused, Stage, offered};
use crate::tui::app::{App, Effect, Msg, Request};
use crate::tui::board::Awaiting;
use crate::tui::commands::{Arg, Command, Says, Takes, Title};
use crate::tui::composer::Edit;
use crate::tui::dialog::Dialog;
use crate::tui::keys::{alt, held};
use crate::tui::spots::List;
use forge::text::place;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::time::Instant;

impl App {
    /// Ask for the words `command` needs and `typed` lacks. With nothing
    /// to pick for one of them, it can't run now: that's why there's no
    /// form.
    pub(in crate::tui) fn ask_for(
        &mut self,
        command: &'static Command,
        needs: &'static [Arg],
        says: &'static Says,
        typed: &[&str],
    ) -> Result<(), String> {
        let fills = Fills::Command {
            command,
            channel: self.current.clone(),
        };
        let mut form = Form::new(fills, needs.iter().filter_map(Field::of).collect());
        // The `⏎` that opens it is one of those it settles after.
        form.entered = Some(Instant::now());
        let left = form.fill(self, typed);
        let picks = |field: &Field| matches!(field.filled, Filled::Picked(_));
        let nothing = |at| picks(&form.fields[at]) && form.offers(self, at).is_empty();
        if (0..form.fields.len()).any(nothing) {
            return Err((says.nothing)(self));
        }
        let started = form.start_with((says.now)(self));
        let first = match form.lacks() {
            Some((at, _)) => at,
            None if started || !left.is_empty() => 0,
            None => form.fields.len(),
        };
        form.at = form.line_of(self, first);
        if !left.is_empty() {
            let (left, usage) = (left.join(" "), command.usage());
            form.refused = Some(Refused::All(format!("left out: {left} · usage: {usage}")));
        }
        self.put_over(form);
        Ok(())
    }

    /// Open `form` with the keys on its first line. A letter opens it, so
    /// the first `⏎` in it is one you mean.
    pub(in crate::tui) fn open_form(&mut self, mut form: Form) {
        form.at = form.line_of(self, 0);
        self.put_over(form);
    }

    fn put_over(&mut self, form: Form) {
        self.spots.scrolled(List::Form, 0);
        for at in 0..form.fields.len() {
            self.spots.scrolled(List::Choices(at), 0);
        }
        self.dialog = Some(Dialog::Form(form));
    }

    /// Before and after what isn't a key of yours: where the last line then
    /// says something else while the keys are on it, `⏎` waits until you've
    /// had the time to read it.
    pub(in crate::tui) fn reads(&self) -> Option<Last> {
        match &self.dialog {
            Some(Dialog::Form(form)) if form.at == Line::Send => Some(form.last(self)),
            _ => None,
        }
    }

    pub(in crate::tui) fn reread(&mut self, before: Option<&Last>) {
        let changed = before.is_some() && self.reads().as_ref() != before;
        if let (true, Some(Dialog::Form(form))) = (changed, &mut self.dialog) {
            form.entered = Some(Instant::now());
        }
    }

    /// A key while a form is open.
    pub(in crate::tui) fn form_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(Dialog::Form(mut form)) = self.dialog.take() else {
            return Vec::new();
        };
        if key.code == KeyCode::Esc {
            return Vec::new();
        }
        // Sent, what you wrote stays as it was sent.
        if form.stage == Stage::Asking {
            match key.code {
                KeyCode::Up => form.step(self, -1),
                KeyCode::Down => form.step(self, 1),
                KeyCode::Tab => form.step_field(self, 1),
                KeyCode::BackTab => form.step_field(self, -1),
                KeyCode::Enter if held(key) => {
                    if let (Some(writing), true) = (form.lines_here(), alt(key)) {
                        writing.insert(BREAK);
                        form.refused = None;
                    }
                }
                KeyCode::Enter => {
                    let hurried = form.hurried();
                    match form.at {
                        Line::Send if hurried => {}
                        Line::Send => return self.send_form(form),
                        _ => self.act_on_line(&mut form),
                    }
                }
                KeyCode::Char(digit @ '1'..='9') if form.has_digits() && !held(key) => {
                    self.pick_by(&mut form, digit);
                }
                _ => self.write_in(&mut form, key),
            }
        }
        self.dialog = Some(Dialog::Form(form));
        Vec::new()
    }

    /// Pick the choice `digit` counts to from the top of the whole list, and
    /// go to the last line, which says what `⏎` then does. It sends nothing.
    fn pick_by(&self, form: &mut Form, digit: char) {
        let nth = digit.to_digit(10).and_then(|d| usize::try_from(d).ok());
        let offers = form.offers(self, 0);
        if let Some(item) = nth.and_then(|nth| offers.get(nth - 1)) {
            form.fields[0].pick(offered(item));
            form.refused = None;
            form.at = Line::Send;
        }
    }

    /// `⏎` on a field or a choice.
    fn act_on_line(&self, form: &mut Form) {
        form.refused = None;
        match form.at.clone() {
            Line::Choice(at, word) => {
                form.fields[at].pick(&word);
                if form.fields[at].takes == Takes::One {
                    form.step_field(self, 1);
                }
            }
            Line::Field(at) => match form.lacks() {
                Some((lacks, why)) if lacks == at => {
                    form.refused = Some(Refused::Field(at, why.into()));
                }
                _ => form.step_field(self, 1),
            },
            Line::Send => {}
        }
    }

    /// Any other key: a letter in a field, `space` on a choice.
    fn write_in(&self, form: &mut Form, key: KeyEvent) {
        match &form.at {
            Line::Field(at) => {
                let Some(edit) = Edit::of(key) else {
                    return;
                };
                if let Filled::Written(writing) = &mut form.fields[*at].filled {
                    writing.edit(edit);
                    form.refused = None;
                }
            }
            Line::Choice(..) if key.code == KeyCode::Char(' ') && !held(key) => {
                self.act_on_line(form);
            }
            Line::Choice(..) | Line::Send => {}
        }
    }

    /// Text you pasted, in the field you're in, as one `line` or with the
    /// breaks of `text` where the field takes them; whether it went there.
    pub(in crate::tui) fn form_pasted(&mut self, line: &str, text: &str) -> bool {
        let Some(Dialog::Form(form)) = &mut self.dialog else {
            return false;
        };
        let (Line::Field(at), Stage::Asking) = (&form.at, &form.stage) else {
            return false;
        };
        let field = &mut form.fields[*at];
        let Filled::Written(writing) = &mut field.filled else {
            return false;
        };
        if let Takes::Lines(_) = field.takes {
            // Both are the same text, character by character.
            let kept = text.trim_end_matches('\n').chars().zip(line.chars());
            kept.for_each(|(c, blanked)| writing.insert(if c == '\n' { BREAK } else { blanked }));
        } else {
            line.chars().for_each(|c| writing.insert(c));
        }
        form.refused = None;
        true
    }

    /// The line you clicked: the keys are on it, and a choice is picked or
    /// put back. The one that sends waits for its `⏎`.
    pub(in crate::tui) fn click_form(&mut self, line: Line) {
        let Some(Dialog::Form(mut form)) = self.dialog.take() else {
            return;
        };
        if form.stage == Stage::Asking && form.lines(self).contains(&line) {
            let choice = matches!(line, Line::Choice(..));
            form.at = line;
            if choice {
                self.act_on_line(&mut form);
            }
        }
        self.dialog = Some(Dialog::Form(form));
    }

    /// `⏎` on the last line: the command runs with the form's words.
    fn send_form(&mut self, mut form: Form) -> Vec<Effect> {
        form.refused = self.elsewhere(&form).map(Refused::All);
        if form.refused.is_some() {
            self.dialog = Some(Dialog::Form(form));
            return Vec::new();
        }
        let gone = form.drop_gone(self);
        let lacks = || form.lacks().map(|(at, why)| (at, why.to_string()));
        if let Some((at, why)) = gone.or_else(lacks) {
            form.refuse(self, Refused::Field(at, why));
            self.dialog = Some(Dialog::Form(form));
            return Vec::new();
        }
        if let Last::Same(_) = form.last(self) {
            return Vec::new();
        }
        match self.run_form(&form) {
            Err(why) => form.refuse(self, why),
            // It may have asked something itself, as `/remove-channel` does.
            Ok(effects) if self.dialog.is_some() => return effects,
            Ok(effects) => match (effects.as_slice(), form.doing()) {
                ([Effect::Request(request)], Some(_)) => {
                    let request = Box::new(request.clone());
                    form.stage = Stage::Sent(request.clone());
                    self.dialog = Some(Dialog::Form(form));
                    return vec![Effect::Request(Request::Filled(request))];
                }
                _ => return effects,
            },
        }
        self.dialog = Some(Dialog::Form(form));
        Vec::new()
    }

    /// Why a form about the channel it was opened in can't be sent now,
    /// if another one is open by now.
    fn elsewhere(&self, form: &Form) -> Option<String> {
        let Fills::Command { command, channel } = &form.fills else {
            return None;
        };
        let title = command.says()?.title;
        let moved = matches!(title, Title::Here(_)) && self.current != *channel;
        let (now, then) = (place(&self.current), place(channel));
        moved.then(|| format!("{now} is open now, and this is about {then}"))
    }

    /// Run the form's command with its words, or change its card.
    fn run_form(&mut self, form: &Form) -> Result<Vec<Effect>, Refused> {
        match &form.fills {
            Fills::Command { command, .. } => {
                let words = form.words();
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let ran = command.run_with(self, &words);
                ran.map_err(|refusal| Refused::All(refusal.why(command)))
            }
            Fills::Card(card) => {
                let call = card.call(&form.fields);
                let call = call.map_err(|(at, why)| Refused::Field(at, why))?;
                let asked = self.ask_board(call, Awaiting::Prompt);
                Ok(vec![asked.map_err(Refused::All)?])
            }
        }
    }

    /// forged answered what a form sent. Done, the form closes; refused, it
    /// says why. One you've closed meanwhile says it in the chat.
    pub(in crate::tui) fn form_answered(&mut self, answer: Answered) -> Vec<Effect> {
        let Answered {
            request,
            msg,
            refused,
        } = answer;
        let waits = match &mut self.dialog {
            Some(Dialog::Form(form)) if form.stage == Stage::Sent(Box::new(request)) => Some(form),
            _ => None,
        };
        match (waits, refused) {
            (None, _) => self.update(msg),
            (Some(_), None) => {
                self.dialog = None;
                self.update(msg)
            }
            (Some(form), Some(why)) => {
                form.stage = Stage::Asking;
                form.refused = Some(Refused::All(why));
                // The board waited for it too. What it would say of it is
                // said in the form.
                if let Msg::Board(_) = msg {
                    self.board.awaiting = None;
                }
                Vec::new()
            }
        }
    }
}
