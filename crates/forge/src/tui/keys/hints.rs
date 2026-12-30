//! The keys valid right now, as the footer shows them (spec §17.3):
//! exactly the keys `keys` handles for the focus you're in, arrows first.

use super::hint::{self, Goes, Hint, TAKE_BACK, fixed};
use super::mode::KeyMode;
use super::nav;
use super::project;
use super::project_files;
use super::stops::Stops;
use crate::tui::after_limit::Switch;
use crate::tui::app::{App, ComposerMode, Part, Screen};
use crate::tui::asks::answers_shown;
use crate::tui::at_once::Number;
use crate::tui::cards::Named;
use crate::tui::completion::What;
use crate::tui::dialog::{Dialog, form};
use crate::tui::factory;
use crate::tui::mentions::Stands;
use crate::tui::new_factory::{Field, Stage};
use crate::tui::page_prompt::About;
use crate::tui::secrets::Item as SecretItem;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::to_card::Plan;
use crate::tui::waiting::Item;
use forge::asks::{Act, Answer};
use forge::text::{clean, place};
use forge_proto::{ApprovalInfo, Ask, GrantScope, LEAD_CHAT, RoutineSwitch, Standing};

/// The keys valid right now, for the footer.
pub fn hints(app: &App) -> Vec<Hint> {
    match app.key_mode() {
        KeyMode::ModelSettings => {
            if app
                .settings
                .models
                .form
                .as_ref()
                .is_some_and(|form| form.saving)
            {
                fixed(&[("", "Saving changes…")])
            } else {
                use crate::tui::settings::models::Control;
                let select = match app.settings.models.form.as_ref().map(|form| &form.at) {
                    Some(Control::Defaults) => "restore defaults",
                    Some(Control::Save) => "save changes",
                    Some(Control::Cancel) => "cancel",
                    _ => "select",
                };
                let mut keys = fixed(&[("↑/↓", "move"), ("⏎", select), ("esc", "cancel")]);
                if app.panes.width >= 80 && crate::tui::view::model_error_overflows(app) {
                    keys.push(Hint::new("pgup/pgdn", "error"));
                }
                keys
            }
        }
        KeyMode::AskEdit(_) => vec![Hint::new("⏎", "keep edit"), hint::way_out("drop edit")],
        KeyMode::SayingNo(_) => {
            // Gone, the ask takes no answer any more.
            let does = app.saying_no_to().map(|ask| match ask.ask {
                Ask::Done(_) => "send",
                Ask::Question(_) => "send answer",
                _ => "deny",
            });
            let mut keys = Vec::from_iter(does.map(|does| Hint::new("⏎", does)));
            // Here what you came for stays longer.
            keys.extend(stops(app).map(|stops| stops.going(Goes::First)));
            keys.push(hint::way_out("back"));
            keys
        }
        KeyMode::Card { .. } => {
            let mut keys = fixed(&[("↑/↓", "pick")]);
            if let Some(card) = app.card() {
                let mention = app.mention_in(card);
                // What it's about is in the messages above it.
                if mention.is_some() && crate::tui::view::chat_scrolls(app) {
                    // Nothing else says that the chat scrolls, so Forge's
                    // state shrinks before this goes.
                    keys.push(Hint::new("pgup/pgdn", "scroll").going(Goes::Next));
                }
                if app.plan_reading().is_some() {
                    keys.push(Hint::new("pgup/pgdn", "read"));
                }
                keys.extend(giving(app, card.id));
                keys.extend(answers(app, card));
                keys.extend(mention.and_then(|(_, stands)| showing(app, stands)));
            }
            if app.screen == Screen::Card {
                keys.push(hint::to_prompt(app));
                keys.push(hint::way_out("back"));
            } else {
                keys.push(hint::out(app));
            }
            keys
        }
        KeyMode::Warning => warning(app),
        KeyMode::Form => form(app),
        KeyMode::NewFactory => new_factory(app),
        KeyMode::Install { settled } => install(app, settled),
        KeyMode::Launch { settled } => launch(app, settled),
        KeyMode::Completing(what) => completing(app, what),
        KeyMode::Typing(composer) => typing(app, composer),
        KeyMode::Navigating(_) => nav::hints(app),
        KeyMode::Within(screen) | KeyMode::Entering(screen) => match screen {
            Screen::Project => project::page_hints(app),
            Screen::Card => project::card_hints(app),
            Screen::ProjectFiles => project_files::hints(app),
            Screen::About => project::about_hints(app),
            Screen::Factory => factory(app),
            Screen::Memory => memory(app),
            Screen::Settings => settings(app),
            Screen::Knowledge => knowledge(app),
            Screen::Waiting => waiting(app),
            Screen::Work => work(app),
            // It has no list for the keys to be in.
            Screen::Chat => Vec::new(),
        },
    }
}

/// A warning's two answers.
fn warning(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if let Some(Dialog::Warning(warning)) = &app.dialog {
        keys.extend(fixed(&[("y", warning.does)]));
    }
    keys.extend(fixed(&[("any other key", "keep it")]));
    keys
}

/// A form's keys, for the line they're on.
fn form(app: &App) -> Vec<Hint> {
    let Some(Dialog::Form(form)) = &app.dialog else {
        return Vec::new();
    };
    if let form::Stage::Sent(_) = form.stage {
        return vec![hint::way_out("close; it goes on")];
    }
    let (enter, tab) = match &form.at {
        form::Line::Field(_) => ("next", None),
        form::Line::Choice(..) => ("pick", Some("next")),
        form::Line::Send => match form.last() {
            form::Last::Does(_) => (form.says().map_or("", |says| says.key), Some("top")),
            form::Last::Needs(_) | form::Last::Sent(_) => ("what's missing", None),
        },
    };
    let mut keys = fixed(&[("↑/↓", "move"), ("⏎", enter)]);
    // `↑/↓` get there too.
    keys.extend(tab.map(|to| Hint::new("tab", to).going(Goes::First)));
    keys.push(hint::way_out("close"));
    keys
}

/// The keys of the completion list: the same four, Enter by what it
/// would do with what you've typed.
fn completing(app: &App, what: What) -> Vec<Hint> {
    let picked = app.completing.picked.is_some();
    let alone = app.named_alone(app.composer.text()).filter(|_| !picked);
    let opens = alone.filter(|_| what == What::References);
    let enter = match what {
        What::Commands | What::Arguments | What::Shell => "run",
        What::Mentions | What::References => opens.as_ref().map_or("complete", Named::opens),
    };
    let mut keys = fixed(&[("↑/↓", "pick"), ("tab", "fill in"), ("⏎", enter)]);
    keys.push(match opens {
        // What `⏎` does then is said nowhere else, so it stays the longest.
        Some(_) => Hint::new("esc", "close"),
        None => hint::way_out("close"),
    });
    keys
}

/// Writing in the composer.
fn typing(app: &App, mode: ComposerMode) -> Vec<Hint> {
    let out = if app.has_page_prompt() {
        hint::way_out("back to the page").or("back")
    } else if app.panes.has_sidebar() && app.has_other_stops() {
        hint::way_out("then ↑/↓ project or bot, ←/→ view").or("back")
    } else {
        hint::way_out("then ←/→ view").or("back")
    };
    match mode {
        ComposerMode::Shell => vec![
            Hint::new("⏎", "run in your shell"),
            out,
            Hint::new("^u", "clear"),
        ],
        ComposerMode::Confirm => {
            let waits = app.composer.plan().is_some_and(Plan::only_waits);
            let enter = if waits { "send" } else { "start" };
            vec![Hint::new("⏎", enter), hint::way_out("edit")]
        }
        _ => {
            let alone = app.named_alone(app.composer.text());
            let enter = match alone.as_ref() {
                Some(named) => named.opens().into(),
                None => sends_to(app),
            };
            let mut keys = vec![Hint::new("⏎", enter)];
            keys.extend(stops(app));
            // Empty, the composer says itself what you could write.
            if mode != ComposerMode::Empty {
                keys.push(Hint::new("@", "a bot").going(Goes::First));
                let cards = app.in_project().is_some();
                keys.extend(cards.then(|| Hint::new("#", "a card").going(Goes::First)));
            }
            keys.push(out);
            keys
        }
    }
}

/// `^c` while you write, only while something goes on here for it to stop.
fn stops(app: &App) -> Option<Hint> {
    let does = match app.to_stop()? {
        Stops::Run(_) => "stop run",
        Stops::RollCall(_) => "stop reading",
        Stops::ComingIn(_) => TAKE_BACK,
    };
    Some(hint::stop(app, does))
}

/// `⏎` on a message: whom or what it goes to.
fn sends_to(app: &App) -> std::borrow::Cow<'static, str> {
    let to = match app.page_about() {
        // The page or the prompt's rule says it.
        Some(About::Bot) => Some(app.work.bot.as_str()),
        Some(_) => None,
        None => app.in_project().or(app.lead()),
    };
    to.map_or("send".into(), |to| format!("send to {}", clean(to)).into())
}

/// What a bot works on, by card.
fn work(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if app.has_work() {
        keys.push(Hint::new("↑/↓", "card"));
        keys.push(Hint::new("⏎", "open"));
    }
    keys.push(hint::to_prompt(app));
    keys.push(hint::out(app));
    keys
}

/// In a bot's memories.
fn memory(app: &App) -> Vec<Hint> {
    let order = if app.memory.least_used {
        "newest first"
    } else {
        "least used first"
    };
    let mut keys = vec![("↑/↓", "memory")];
    if app.memory.current().is_some() {
        keys.extend([("e", "edit"), ("d", "delete")]);
    }
    keys.extend([("a", "add"), ("u", order)]);
    let mut keys = fixed(&keys);
    keys.push(hint::to_prompt(app));
    keys.push(hint::out(app));
    keys
}

/// On the Settings screen: `⏎` acts on the selected line, and the footer
/// says how; `d` deletes a secret's value or disconnects a server. `space`
/// and `s` do as `⏎` where they switch or set, unsaid. A value is typed
/// hidden; the rest of one that was cut short goes nowhere until `esc`, or
/// `⏎` as you'd have ended it. While `↑`/`↓` read past the selected line,
/// only they and the way out are said.
fn settings(app: &App) -> Vec<Hint> {
    let page = &app.secrets;
    if page.cut_short {
        return vec![hint::way_out("go on")];
    }
    if page.entering.is_some() {
        return fixed(&[("⏎", "keep it"), ("esc", "cancel")]);
    }
    if let (Some(_), Number::Known(now)) = (app.at_once.typed(), &app.at_once.number) {
        let mut hints = vec![Hint::new(format!("1–{}", now.most), "number")];
        hints.extend(fixed(&[("⏎", "keep it"), ("esc", "cancel")]));
        return hints;
    }
    let mut hints = fixed(&[("↑/↓", "setting")]);
    // Without a factory there's nobody to write to.
    let ask = app.has_page_prompt().then(|| hint::to_prompt(app));
    // Nothing acts on a line you've read past.
    if !crate::tui::view::settings_picked_shown(app) {
        hints.extend(ask);
        hints.push(hint::out(app));
        return hints;
    }
    let mut keys = Vec::new();
    let line = app.settings_line();
    match (&line, page.find(&line)) {
        (Line::Models, _) => match app.settings.models.status {
            crate::tui::settings::models::Status::Ready(_) => keys.push(("⏎", "change")),
            crate::tui::settings::models::Status::Unavailable(_) => keys.push(("⏎", "try again")),
            _ => {}
        },
        (Line::Mac(Setting::Colors), _) => keys.push(("⏎", on_off(app.settings.colors))),
        (Line::Mac(Setting::Mouse), _) if app.mouse_captured => keys.push(("⏎", "give it back")),
        (Line::Mac(Setting::Mouse), _) => keys.push(("⏎", "take it")),
        (Line::Mac(Setting::Prompt), _) if app.prompt_off => keys.push(("⏎", "show it")),
        (Line::Mac(Setting::Prompt), _) => keys.push(("⏎", "hide it")),
        (Line::Mac(Setting::AfterLimit), _) => match app.after_limit.switch {
            Switch::GoesOn => keys.push(("⏎", on_off(true))),
            Switch::AsksYou => keys.push(("⏎", on_off(false))),
            Switch::Loading | Switch::Failed(_) => {}
        },
        (Line::Mac(Setting::AtOnce), _) => {
            keys.extend(app.at_once.changeable().map(|_| ("⏎", "change")));
        }
        (_, Some(SecretItem::Secret(s))) if s.set => {
            keys.extend([("⏎", "replace"), ("d", "delete")]);
        }
        (_, Some(SecretItem::Secret(_))) => keys.push(("⏎", "set")),
        (_, Some(SecretItem::Server(s))) if s.connected => {
            keys.extend([("⏎", "connect again"), ("d", "disconnect")]);
        }
        (_, Some(SecretItem::Server(_))) => keys.push(("⏎", "connect")),
        _ => {}
    }
    let mut keys = fixed(&keys).into_iter();
    // What the lit line does stays longer than the way to the prompt.
    hints.extend(keys.next());
    hints.extend(ask);
    hints.extend(keys);
    hints.push(hint::out(app));
    hints
}

/// `/install`'s form: `esc` drops it until it's sent; once it has settled,
/// the arrows read it, `v` shows each file in full or by path, and `⏎`
/// installs once it's been read to its end and nothing in it is refused.
fn install(app: &App, settled: bool) -> Vec<Hint> {
    use crate::tui::install::Stage;
    let Some(form) = app.install_form() else {
        return Vec::new();
    };
    if matches!(form.stage, Stage::Installing(_)) {
        return Vec::new();
    }
    if !settled {
        return vec![hint::way_out("cancel")];
    }
    if form.picking {
        let keys = format!("1–{}", app.narrowable());
        return vec![
            Hint::new(keys, "whose permissions to narrow"),
            hint::way_out("back"),
        ];
    }
    let mut keys = Vec::new();
    let (rows, room) = crate::tui::view::install_window(app);
    if rows > room {
        keys.push(("↑/↓", "read"));
    }
    keys.push((
        "v",
        if form.files {
            "paths only"
        } else {
            "every file in full"
        },
    ));
    match app.narrowable() {
        0 => {}
        1 => keys.push(("p", "narrow its permissions")),
        _ => keys.push(("p", "narrow a bot's permissions")),
    }
    if app.installable() {
        keys.push(("⏎", "install"));
    }
    let mut keys = fixed(&keys);
    keys.push(hint::way_out("cancel"));
    keys
}

/// The folders of the first factory: `⏎` goes from one to the next, and
/// from the last has it made.
fn new_factory(app: &App) -> Vec<Hint> {
    let Some(form) = app.new_factory_form() else {
        return Vec::new();
    };
    let [enter, other] = match (form.stage, form.field) {
        (Stage::Making | Stage::Made, _) => return fixed(&[("esc", "back")]),
        (Stage::Asking, Field::Project) => [("⏎", "next"), ("tab", "the factory")],
        (Stage::Asking, Field::Factory) => [("⏎", "make the factory"), ("tab", "your code")],
    };
    fixed(&[enter, other, ("esc", "back")])
}

/// First launch's form: `y`/`n` to its question, your answer, then the
/// list's keys once it has settled; `esc` leaves it until it's sent.
fn launch(app: &App, settled: bool) -> Vec<Hint> {
    use crate::tui::first_launch::Step;
    let Some(form) = app.launch_form() else {
        return Vec::new();
    };
    let mut keys = match form.step {
        Step::Adding => return Vec::new(),
        Step::Answering => fixed(&[("⏎", "send")]),
        _ if !settled => Vec::new(),
        Step::Asking => {
            let mut keys = fixed(&[("↑/↓", "pick")]);
            keys.extend(form.picked.map(|_| Hint::new("⏎", "give it")));
            keys.extend(fixed(&[
                ("y", "read it"),
                ("n", "don't"),
                ("/install", "use a template"),
            ]));
            keys
        }
        Step::Picking => {
            let mut keys = fixed(&[("↑/↓", "bot"), ("space", "tick"), ("p", "permissions")]);
            if form.held().is_none() {
                let n = form.ticked().count();
                let bots = if n == 1 { "bot" } else { "bots" };
                keys.push(Hint::new("⏎", format!("add {n} {bots}")));
            }
            keys.push(Hint::new("/install", "use a template"));
            keys
        }
        Step::Opening | Step::Reading | Step::Suggesting => Vec::new(),
    };
    keys.push(hint::way_out("later"));
    keys
}

/// In the Knowledge screen's list: `⏎` opens the selected document in your
/// text editor; `space` pins it or takes its pin off; `t` groups by folder or
/// by what the documents are.
fn knowledge(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    let current = app.knowledge.current();
    if current.is_some() {
        keys.push(Hint::new("↑/↓", "document"));
        keys.push(Hint::new("⏎", "open"));
    }
    keys.push(hint::to_prompt(app));
    if let Some(document) = current {
        let pin = if document.pinned { "unpin" } else { "pin" };
        keys.push(Hint::new("space", pin));
        if app.knowledge.text().is_some_and(Result::is_ok) {
            keys.push(Hint::new("pgup/pgdn", "read"));
        }
        let group = if app.knowledge.folders {
            "by what"
        } else {
            "by folder"
        };
        keys.push(Hint::new("t", group));
    }
    keys.push(hint::out(app));
    keys
}

/// What a key does to what's switched `on`, or off.
fn on_off(on: bool) -> &'static str {
    if on { "switch off" } else { "switch on" }
}

/// In one of the factory page's lists: what `⏎` opens, and a routine's keys
/// or a run's.
fn list(app: &App) -> Vec<Hint> {
    let item = app.factory_item();
    let mut keys = vec![("↑/↓", "pick")];
    let run = app.run_of_item();
    let opens = match &item {
        None => None,
        Some(factory::Item::Page(part)) => Some(part.name()),
        Some(_) if !crate::tui::view::beside(app) && !app.factory.open => Some("open"),
        Some(factory::Item::Run(_)) => run.map(|_| "all steps"),
        Some(_) => run.map(|_| "newest run"),
    };
    keys.extend(opens.map(|what| ("⏎", what)));
    let page = app.factory.part != Part::Overview;
    if app.factory.open {
        // The way back stays in a narrow footer, which it's drawn in.
        keys.push(("esc", "list"));
    }
    // The row that says how much is cut names these too.
    if crate::tui::view::factory_reading(app).is_some_and(|r| !r.fits()) {
        keys.push(("pgup/pgdn", "read"));
    }
    let mut hints = fixed(&keys);
    hints.push(hint::to_prompt(app));
    let mut keys = Vec::new();
    if let Some(factory::Item::Routine(name)) = &item
        && let Some(picked) = app.routines.named(name)
    {
        keys.push(("space", on_off(picked.switch == RoutineSwitch::On)));
        keys.push(("r", "run now"));
    }
    if app.selected_run().is_some_and(|run| run.status.is_active()) {
        keys.push(("^c", "stop"));
    }
    if app.can_pause() {
        keys.push(("p", "pause all"));
    }
    hints.extend(fixed(&keys));
    hints.extend(match (app.factory.open, page) {
        (true, _) => None,
        (false, true) => Some(hint::way_out(Part::Overview.name())),
        (false, false) => Some(hint::out(app)),
    });
    hints
}

/// In what the factory's work used: a text, read on.
fn used(app: &App) -> Vec<Hint> {
    let reading = crate::tui::view::factory_reading(app);
    let more = reading.is_some_and(|reading| !reading.fits());
    let mut keys = Vec::from_iter(more.then(|| Hint::new("↑/↓", "scroll")));
    keys.push(hint::to_prompt(app));
    keys.push(hint::out(app));
    keys
}

/// On the factory page, or on the runs or the log that it opens.
fn factory(app: &App) -> Vec<Hint> {
    match app.factory.part {
        Part::Overview | Part::Routines | Part::Connections => list(app),
        Part::Used => used(app),
        Part::Log => log(app),
        Part::Runs => runs(app),
    }
}

fn log(app: &App) -> Vec<Hint> {
    if app.log.typing.is_some() {
        return fixed(&[("⏎", "search"), ("esc", "cancel")]);
    }
    let esc = if app.log.search.is_empty() {
        Part::Overview.name()
    } else {
        "clear search"
    };
    let mut keys = fixed(&[("↑/↓", "line")]);
    keys.push(hint::to_prompt(app));
    keys.push(Hint::new("f", "find"));
    keys.push(hint::way_out(esc));
    keys
}

fn runs(app: &App) -> Vec<Hint> {
    let mut keys = fixed(&[("↑/↓", "run")]);
    // Where the move keys stay in a narrow footer.
    if crate::tui::view::steps_scroll(app) {
        keys.push(Hint::new("pgup/pgdn", "steps"));
    }
    keys.push(hint::to_prompt(app));
    match app.selected_run().map(|run| (run.standing, run.status)) {
        Some((Standing::Interrupted, _)) => {
            keys.extend(fixed(&[("r", "resume"), ("d", "discard")]));
        }
        // Both outlast the keys that only move, beside a footer that says
        // you're at the limit.
        Some((Standing::WaitsForClaude, _)) => {
            let both = fixed(&[("r", "go on now"), ("^c", "stop")]).into_iter();
            keys.extend(both.map(|hint| hint.going(Goes::NextToLast)));
        }
        Some((Standing::CanGoOn, _)) => {
            let both = fixed(&[("r", "go on"), ("^c", "stop")]).into_iter();
            keys.extend(both.map(|hint| hint.going(Goes::NextToLast)));
        }
        Some((_, status)) if status.is_active() => keys.push(Hint::new("^c", "stop")),
        _ => {}
    }
    keys.push(hint::way_out(app.factory.back.name()));
    keys
}

/// Among Waiting's items: how to move, the lit one's keys, then how to
/// leave.
fn waiting(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if app.waiting() > 1 {
        keys.push(Hint::new("↑/↓", "ask"));
    }
    let more = crate::tui::view::waiting_reading(app).is_some_and(|reading| !reading.fits());
    if more || app.plan_reading().is_some() {
        keys.push(Hint::new("pgup/pgdn", "read"));
    }
    // Until its answers are in view its keys only bring them back.
    let in_view = app.answers_in_view();
    match (app.waiting_selected(), app.card()) {
        _ if !in_view => {}
        (Some(Item::Run(_)), _) => keys.extend(fixed(&[("r", "resume"), ("d", "discard")])),
        (Some(Item::Starting(_)), _) => keys.push(Hint::new("^c", "stop it")),
        (Some(Item::GoOn), _) => keys.push(Hint::new("y", "go on")),
        (Some(Item::Ask(_)), Some(card)) => keys.extend(answered_by(app, card)),
        _ => {}
    }
    let does = app.waiting_selected().and_then(|item| {
        if in_view {
            opens(app, item).map(|what| format!("open {what}"))
        } else {
            Some("back to the answers".into())
        }
    });
    keys.extend(does.map(|does| Hint::new("⏎", does)));
    keys.push(hint::to_prompt(app));
    keys.push(hint::out(app));
    keys
}

/// The keys of the answers to the lit ask, which its card says each of:
/// `1–4, n, e answer`.
fn answered_by(app: &App, card: &ApprovalInfo) -> Option<Hint> {
    let ask = &card.ask;
    let keys: Vec<char> = taken(app, card).iter().map(Answer::key).collect();
    let (digits, letters): (Vec<char>, Vec<char>) =
        keys.into_iter().partition(char::is_ascii_digit);
    let digits = match digits[..] {
        [first, .., last] => Some(format!("{first}–{last}")),
        [only] => Some(only.to_string()),
        [] => None,
    };
    let letters = letters.iter().map(ToString::to_string);
    let keys: Vec<String> = digits.into_iter().chain(letters).collect();
    let does = match ask {
        Ask::Question(q) if q.choices.is_empty() => "answer in words",
        _ => "answer",
    };
    let hint = Hint::new(keys.join(", "), does).going(Goes::OnTheCard);
    (!keys.is_empty()).then_some(hint)
}

/// The answers the ask on the `card` takes now: a yes to a plan only once
/// it's read.
fn taken(app: &App, card: &ApprovalInfo) -> Vec<Answer> {
    let mut shown = answers_shown(&card.ask);
    shown.retain(|answer| !app.waits_to_be_read(card.id, &card.ask, answer.act));
    shown
}

/// Where `item` arose, as `⏎` opens it; none if that's in several places.
fn opens(app: &App, item: Item) -> Option<String> {
    let at = match item {
        Item::GoOn => return None,
        item => app.arose_in(item).unwrap_or(LEAD_CHAT),
    };
    Some(place(at))
}

/// `o` on what's about a card, which its own words name too.
fn its_card() -> Hint {
    Hint::new("o", "its card").going(Goes::First)
}

/// `o` on a mention: its message, or the card its comment is on. There's no
/// such key where Forge doesn't know which that is, or the message's first
/// row is in view above the card.
fn showing(app: &App, stands: Stands<'_>) -> Option<Hint> {
    let hint = match stands {
        Stands::OnCard(_) => its_card(),
        // The card says it too.
        Stands::Message(_) | Stands::InChat => Hint::new("o", "its message").going(Goes::First),
    };
    app.shows_more_of(stands).then_some(hint)
}

/// `⏎`, once you've picked an answer in ask `id`'s card: the card shows
/// which.
fn giving(app: &App, id: u64) -> Vec<Hint> {
    match app.asks.picked(id) {
        Some(_) => fixed(&[("⏎", "give it")]),
        None => Vec::new(),
    }
}

/// The answers an ask's card shows where you are, each by its key. A footer
/// has room for one hint for a permission ask's allows when some keep a
/// rule: `1–4 allow`, then `y` for the one recommended, for this run; the
/// card says each.
///
/// Whether a card is done is said in short too: its card names every bot and
/// card a yes starts. So is a question: its choices are its bot's words.
fn answers(app: &App, card: &ApprovalInfo) -> Vec<Hint> {
    let ask = &card.ask;
    if matches!(ask, Ask::Question(_)) {
        return answered_by(app, card).into_iter().collect();
    }
    let offered = taken(app, card);
    let on_the_card = |key: String, does| Hint::new(key, does).going(Goes::OnTheCard);
    // What a yes starts may be long, and its card names it all.
    let short = match ask {
        Ask::Plan(_) | Ask::NewBot(_) => Some(["make it", "not this"]),
        Ask::ProjectChange(_) => Some(["change it", "leave it"]),
        Ask::BotChange(_) => Some(["change them", "leave them"]),
        _ => None,
    };
    if let Some([yes, no]) = short {
        let short = |a: Answer| match a.act {
            Act::Answer(GrantScope::Deny) => on_the_card("n".into(), no.into()),
            _ => on_the_card("y".into(), yes.into()),
        };
        return offered.into_iter().map(short).collect();
    }
    if let Ask::Done(done) = ask {
        let again = done.missed.as_ref().is_some_and(|missed| missed.again);
        let [yes, no] = if again {
            ["try again", "not yet"]
        } else {
            ["done", "not yet"]
        };
        let short = |a: Answer| match a.act {
            Act::SayWhatsMissing => on_the_card("n".into(), no.into()),
            _ => on_the_card("y".into(), yes.into()),
        };
        return offered.into_iter().map(short).collect();
    }
    let keeps = offered
        .iter()
        .any(|a| a.act == Act::Answer(GrantScope::Run));
    let allows = offered.iter().filter(|a| a.key().is_ascii_digit()).count();
    let mut keys = Vec::new();
    for a in offered {
        keys.push(match a.act {
            Act::Answer(GrantScope::Once) if keeps => {
                on_the_card(format!("1–{allows}"), "allow".into())
            }
            // The card's own key for it is a digit.
            Act::Answer(GrantScope::Run) => Hint::new("y", a.label).going(Goes::First),
            Act::Answer(GrantScope::Mac | GrantScope::Team) => continue,
            _ => on_the_card(a.key().to_string(), a.label),
        });
    }
    keys
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{Focus, Msg, Part};
    use crate::tui::keys::tests::{hint_line, run, with_bots};
    use forge_proto::{RunStatus, RunSummary, WaitReason};

    #[test]
    fn stopping_a_run_is_offered_only_while_one_runs_here() {
        let mut app = with_bots();
        assert!(!hint_line(&app).contains("^c"), "{}", hint_line(&app));
        app.update(Msg::Runs(vec![run(1, "ops", RunStatus::Running)]));
        assert!(!hint_line(&app).contains("^c"), "it runs elsewhere");
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
        assert!(
            hint_line(&app).contains("^c stop run"),
            "{}",
            hint_line(&app)
        );
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
        assert!(!hint_line(&app).contains("^c"), "it ended");
    }

    /// Empty, the composer names `@`, `/` and `!` itself, and what you've
    /// written can only take an `@` more.
    #[test]
    fn the_footer_doesnt_repeat_what_the_composer_says() {
        use crate::tui::keys::tests::type_text;
        let mut app = with_bots();
        assert_eq!(hint_line(&app), "⏎ send to lead · esc then ←/→ view");
        type_text(&mut app, "look at this");
        let keys = "⏎ send to lead · @ a bot · esc then ←/→ view";
        assert_eq!(hint_line(&app), keys);
    }

    #[test]
    fn esc_leads_from_a_projects_chat_to_its_views() {
        let mut app = with_bots();
        app.go_to_chat("shop", Focus::Typing);
        assert_eq!(hint_line(&app), "⏎ send to shop · esc then ←/→ view");
        app.go_out();
        let around = "esc projects and bots · ←/→ view · ⏎ write";
        assert_eq!(hint_line(&app), around);
    }

    #[test]
    fn a_run_offers_only_the_keys_its_state_takes() {
        use WaitReason::{GoOn, Permission, Provider};
        let mut app = with_bots();
        app.open_part(Part::Runs);
        let interrupted = "r resume · d discard · ";
        for (status, wait_reason, keys) in [
            (RunStatus::Interrupted, None, interrupted),
            (RunStatus::Running, None, "^c stop · "),
            (RunStatus::Waiting, Some(Permission), "^c stop · "),
            (
                RunStatus::Waiting,
                Some(Provider),
                "r go on now · ^c stop · ",
            ),
            (RunStatus::Waiting, Some(GoOn), "r go on · ^c stop · "),
            (RunStatus::Completed, None, ""),
            (RunStatus::Failed, None, ""),
        ] {
            app.update(Msg::Runs(vec![RunSummary {
                wait_reason,
                standing: crate::tui::stands::run(status, wait_reason),
                ..run(1, "all", status)
            }]));
            let all = format!("↑/↓ run · tab ask · {keys}esc activity");
            assert_eq!(hint_line(&app), all, "{status:?} {wait_reason:?}");
        }
    }

    /// The ask under it has a `y` too, which its card says by a digit.
    #[test]
    fn a_warnings_yes_is_kept_as_long_as_its_no_whatever_is_asked_under_it() {
        use crate::tui::keys::asks::tests::{ask, show};
        let mut app = crate::tui::dialog::tests::discarding_by_command();
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        let [yes, no] = &*super::hints(&app) else {
            panic!("{}", hint_line(&app));
        };
        assert_eq!((&*yes.key, yes.goes), ("y", no.goes));
    }

    #[test]
    fn enter_says_it_opens_the_card_when_a_card_is_all_you_wrote() {
        use crate::tui::board::BoardMsg;
        use crate::tui::board::tests::shop_board;
        use crate::tui::keys::tests::type_text;

        let mut app = with_bots();
        app.update(Msg::Board(BoardMsg::Loaded(shop_board())));
        type_text(&mut app, "#6");
        assert!(
            hint_line(&app).contains("⏎ complete"),
            "{}",
            hint_line(&app)
        );
        type_text(&mut app, "1");
        assert!(app.completion().is_some(), "the list still says which card");
        assert!(
            hint_line(&app).contains("⏎ open the card"),
            "{}",
            hint_line(&app)
        );
        type_text(&mut app, " ");
        assert!(
            hint_line(&app).starts_with("⏎ open the card"),
            "{}",
            hint_line(&app)
        );
        type_text(&mut app, "is late");
        assert!(hint_line(&app).starts_with("⏎ send"), "{}", hint_line(&app));
    }
}
