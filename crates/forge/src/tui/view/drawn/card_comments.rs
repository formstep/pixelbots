//! Printable current-card reader activity; fixtures only, no production UI.
//! `cargo test -p forge --locked --bin forge card_comments_as_drawn -- --nocapture --test-threads 1`

use super::{App, Msg, Theme, buffer, call, chat, event, rows};
use forge_proto::StepStatus;

#[derive(Clone, Copy)]
enum State {
    Folded,
    Expanded,
    Failed,
    Long,
}

fn fixture(state: State) -> App {
    let mut app = chat("I'll read the rest of my report on the card.", &[]);
    let target = match state {
        State::Long => "#9223372036854775807 part 18446744073709551615",
        _ => "#185 part 2",
    };
    let mut called = call("r1", "read_card_comments", target);
    if matches!(state, State::Failed | State::Long) {
        called.status = StepStatus::Failed;
    }
    app.update(Msg::Activity(vec![event(1, 20, &called)]));
    if !matches!(state, State::Folded) {
        app.folds.switch("r1");
    }
    app
}

pub(super) fn screens() -> Vec<(&'static str, App)> {
    [
        ("card-comments-folded", State::Folded),
        ("card-comments-expanded", State::Expanded),
        ("card-comments-failed", State::Failed),
        ("card-comments-long", State::Long),
    ]
    .into_iter()
    .map(|(name, state)| (name, fixture(state)))
    .collect()
}

#[test]
fn card_comments_as_drawn() {
    for (name, mut app) in screens() {
        for (width, height) in [(60, 20), (80, 24), (164, 44)] {
            app.update(Msg::Resized { width, height });
            for (theme, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let shown = rows(&buffer(&app, &theme, width, height));
                let text = shown.join("\n");
                let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
                println!("\n== {name}, {width}×{height}, {colors}\n\n{text}");
                assert_eq!(shown.len(), usize::from(height));
                match name {
                    "card-comments-folded" => {
                        assert!(text.contains("1 read"));
                        assert!(!text.contains("comments on"));
                    }
                    "card-comments-expanded" => {
                        assert!(words.contains("read comments on #185 part 2"));
                    }
                    "card-comments-failed" => {
                        assert!(words.contains("read comments on #185 part 2 · failed"));
                    }
                    "card-comments-long" => {
                        // Cut where it's too long, but it says it failed.
                        let said = match width {
                            60 => "read comments on #922337203685477580… · failed",
                            80 => {
                                "read comments on #9223372036854775807 part 1844674407370… · failed"
                            }
                            _ => {
                                "read comments on #9223372036854775807 part 18446744073709551615 · failed"
                            }
                        };
                        assert!(words.contains(said), "{width}: {words}");
                    }
                    _ => unreachable!("only the four registered fixtures"),
                }
            }
        }
    }
}
