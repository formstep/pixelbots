//! What a bot did with a tool, in a verb and what it acted on. The apps say
//! it by a port of this, held to it by a fixture (docs/spec-ios.md §8.9).
//! Which steps are shown, and where, is theirs.

/// What stands before the name of a project's file.
pub const PROJECT_FILE: &str = "project file ";

/// A tool and its journal line (`read_file src/lib.rs`) as a verb and what
/// it acted on, on one line. No name Forge has for a tool inside shows; one
/// it doesn't know is said as it is.
///
/// Both come from a bot: a caller that prints to a terminal takes the
/// escapes out of them first.
pub fn words(tool: &str, summary: &str) -> (String, String) {
    let tool = tool.replace('\n', " ");
    let summary = summary.replace('\n', " ");
    let on = summary
        .strip_prefix(tool.as_str())
        .map_or(summary.as_str(), str::trim_start);
    let (verb, target) = match tool.as_str() {
        // An event from before its tool was kept apart says it all itself.
        "" => ("", on.to_string()),
        "read_file" => ("read", on.to_string()),
        "list_files" => ("list", on.to_string()),
        "search_files" => ("search", on.to_string()),
        "write_file" => ("write", on.to_string()),
        "edit_file" => ("edit", on.to_string()),
        "delete_file" => ("delete", on.to_string()),
        "run_command" => ("run", on.to_string()),
        // Forged says `Export in shop` of one in another project.
        "create_card" | "create_card_in_project" => ("create", format!("card {on}")),
        "create_ready_card" => ("create", format!("Ready card {on}")),
        "comment_on_card" => ("comment", format!("on {on}")),
        "read_card_comments" => ("read", format!("comments on {on}")),
        "move_card" | "move_card_to_project" => ("move", format!("card {on}")),
        "edit_card" => ("edit", format!("card {on}")),
        "propose_project" => ("propose", format!("project {on}")),
        "change_project" => ("propose", format!("change to project {on}")),
        "read_bot" => ("read", format!("bot {on}")),
        "propose_bot" => ("propose", format!("bot {on}")),
        "change_bot" => ("propose", format!("instructions for {on}")),
        "read_skill" => ("read", format!("skill {on}")),
        // Forged says a path in the factory or a term, and nothing of the
        // list.
        "read_knowledge" if on.is_empty() => ("list", "the factory's knowledge".to_string()),
        "read_knowledge" if on.contains('/') => ("read", on.to_string()),
        "read_knowledge" => ("read", format!("term {on}")),
        "propose_new_skill" => ("propose", format!("new skill {on}")),
        "propose_skill_change" => ("propose", format!("change to skill {on}")),
        "propose_brief" => ("propose", format!("brief {on}")),
        // The journal has the glossary's path before the term.
        "propose_glossary_term" => {
            let term = on.split_once(": ").map_or(on, |(_, term)| term);
            ("propose", format!("term {term}"))
        }
        "propose_adr" => ("propose", format!("decision {on}")),
        "save_memory" => ("save", format!("memory: {on}")),
        // Forged says `5: it's wrong` of one that's dropped, and the words
        // or the number of what's looked up.
        "drop_memory" => ("drop", format!("memory {on}")),
        // `held 3, 5; wrong 7`.
        "judge_memories" => ("judge", format!("memories: {on}")),
        "find_memories" => ("find", format!("memory: {on}")),
        "leave_note" => ("leave", format!("note {on}")),
        "show_result" => ("show", format!("result: {on}")),
        "list_kept_files" => ("list", "the project's files".to_string()),
        "read_kept_file" => ("read", format!("{PROJECT_FILE}{on}")),
        "write_kept_file" => ("write", format!("{PROJECT_FILE}{on}")),
        "remove_kept_file" => ("remove", format!("{PROJECT_FILE}{on}")),
        "ask_bot" => ("ask", on.to_string()),
        "ask_you" => ("ask", format!("you {on}")),
        "factory_overview" => {
            let part = match on {
                "board" => "the boards",
                "runs" => "the runs",
                "waiting" => "what waits for you",
                "next" => "what's next",
                // The whole, or a part it hasn't.
                _ => "how the factory is",
            };
            ("read", part.to_string())
        }
        // Of a run from when bots had setups (ADR 23): no bot has it now.
        "finish_setup" => ("finish", "setup".to_string()),
        other => match other.split_once("__") {
            Some((server, tool)) => ("call", format!("{server} {tool} {on}")),
            None => ("use", format!("{other} {on}")),
        },
    };
    (verb.to_string(), target.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of Forge's tools are forged's, which this crate can't use:
    /// they're read from its source, so a new tool can't be forgotten here.
    fn forges_tools() -> Vec<String> {
        let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../forged/src/tools/named.rs");
        let source = std::fs::read_to_string(source).expect("forged's tools");
        let many: usize = source
            .split_once("pub const ALL: [Self; ")
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(many, _)| many.parse().ok())
            .expect("how many tools there are");
        let (_, names) = source
            .split_once("fn facts(self)")
            .expect("the tools' names");
        let (names, _) = names.split_once("pub fn ").expect("the next function");
        // Each tool's arm starts with its name: `=> ("read_file", …`.
        let names: Vec<String> = names
            .split("=> (")
            .skip(1)
            .filter_map(|arm| arm.split('"').nth(1))
            .map(str::to_string)
            .collect();
        assert_eq!(names.len(), many, "{names:?}");
        names
    }

    /// What `Step.words` in apps/ios says too: its test reads this
    /// (docs/spec-ios.md §8.9). Each of Forge's tools is in it, so a new one
    /// leaves the fixture behind until it's written anew, and then fails the
    /// app's test until the app has words for it.
    #[test]
    fn the_iphone_app_says_what_a_step_did_the_same() {
        let tools = forges_tools();
        // One of old runs, one of a server and one nobody knows.
        let others = ["finish_setup", "github__create__issue", "mcp_tool"];
        let named = tools
            .iter()
            .map(String::as_str)
            .chain(others)
            .map(|tool| (tool, format!("{tool} docs/A.md: a b ")));
        let odd = [
            ("", "read_file src/lib.rs"),
            ("read_card_comments", "read_card_comments #185 part 2"),
            ("list_kept_files", "list_kept_files"),
            ("read_knowledge", "read_knowledge"),
            ("read_knowledge", "read_knowledge Card's copy"),
            ("factory_overview", "factory_overview"),
            ("factory_overview", "factory_overview board"),
            ("factory_overview", "factory_overview runs"),
            ("factory_overview", "factory_overview waiting"),
            ("factory_overview", "factory_overview next"),
            ("run_command", "cargo test"),
            ("run_command", "run_command cargo\ntest"),
            ("propose_glossary_term", "propose_glossary_term Order"),
        ];
        let odd = odd.map(|(tool, summary)| (tool, summary.to_string()));
        let cases = named.chain(odd).map(|(tool, summary)| {
            let (verb, target) = words(tool, &summary);
            serde_json::json!({ "tool": tool, "summary": summary, "verb": verb, "on": target })
        });
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../forge/tests/phone/steps.json"
        );
        forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
    }

    #[test]
    fn a_call_reads_as_a_verb_and_what_it_acted_on() {
        for (tool, on, says) in [
            ("list_files", ".", "list ."),
            ("create_card", "Flaky test", "create card Flaky test"),
            ("create_ready_card", "Export", "create Ready card Export"),
            ("comment_on_card", "#12", "comment on #12"),
            (
                "read_card_comments",
                "#185 part 2",
                "read comments on #185 part 2",
            ),
            ("move_card", "#12 to Review", "move card #12 to Review"),
            ("edit_card", "#12", "edit card #12"),
            (
                "create_card_in_project",
                "Export in shop",
                "create card Export in shop",
            ),
            (
                "move_card_to_project",
                "#12 to shop",
                "move card #12 to shop",
            ),
            (
                "propose_project",
                "csv-export",
                "propose project csv-export",
            ),
            ("change_project", "shop", "propose change to project shop"),
            ("read_bot", "qa", "read bot qa"),
            ("propose_bot", "docs", "propose bot docs"),
            ("change_bot", "qa", "propose instructions for qa"),
            ("read_skill", "tests/SKILL.md", "read skill tests/SKILL.md"),
            ("read_knowledge", "", "list the factory's knowledge"),
            (
                "read_knowledge",
                "bots/qa/system.md",
                "read bots/qa/system.md",
            ),
            ("read_knowledge", "Card's copy", "read term Card's copy"),
            (
                "propose_glossary_term",
                "knowledge/GLOSSARY.md: Order: a purchase",
                "propose term Order: a purchase",
            ),
            ("save_memory", "uses SQLite", "save memory: uses SQLite"),
            ("drop_memory", "5: it's wrong", "drop memory 5: it's wrong"),
            (
                "judge_memories",
                "held 3, 5; wrong 7",
                "judge memories: held 3, 5; wrong 7",
            ),
            ("find_memories", "tests", "find memory: tests"),
            ("leave_note", "for qa: look", "leave note for qa: look"),
            ("show_result", "It opens", "show result: It opens"),
            ("list_kept_files", "", "list the project's files"),
            ("read_kept_file", "plan.md", "read project file plan.md"),
            ("write_kept_file", "7", "write project file 7"),
            ("remove_kept_file", "a.md", "remove project file a.md"),
            ("ask_bot", "qa: is it done?", "ask qa: is it done?"),
            ("ask_you", "about the button", "ask you about the button"),
            ("factory_overview", "", "read how the factory is"),
            ("factory_overview", "board", "read the boards"),
            ("factory_overview", "runs", "read the runs"),
            ("factory_overview", "waiting", "read what waits for you"),
            ("factory_overview", "next", "read what's next"),
            ("factory_overview", "odd", "read how the factory is"),
            ("finish_setup", "", "finish setup"),
            (
                "github__create__issue",
                r#"{"title":"x"}"#,
                r#"call github create__issue {"title":"x"}"#,
            ),
            ("odd", "x", "use odd x"),
        ] {
            let (verb, target) = words(tool, &format!("{tool} {on}"));
            assert_eq!(format!("{verb} {target}"), says, "{tool}");
        }
    }

    #[test]
    fn each_of_forges_tools_has_a_short_verb_and_never_shows_its_name() {
        for name in forges_tools() {
            let (verb, target) = words(&name, &format!("{name} x"));
            assert!((1..=7).contains(&verb.len()), "{name}: {verb}");
            assert_ne!(verb, "use", "{name} has no verb of its own");
            assert!(!format!("{verb} {target}").contains(&name), "{name}");
        }
    }
}
