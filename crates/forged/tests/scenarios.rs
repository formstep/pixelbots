//! Scenario tests: an in-process daemon driven through the real client, with
//! scripted model turns (spec §18). One test binary for all of them, so the
//! daemon links once.

#[path = "scenarios/after_limit.rs"]
mod after_limit;
#[path = "scenarios/agent.rs"]
mod agent;
#[path = "scenarios/arriving.rs"]
mod arriving;
#[path = "scenarios/arriving_limits.rs"]
mod arriving_limits;
#[path = "scenarios/ask_names.rs"]
mod ask_names;
#[path = "scenarios/asked_again.rs"]
mod asked_again;
#[path = "scenarios/asked_from_outside.rs"]
mod asked_from_outside;
#[path = "scenarios/asks.rs"]
mod asks;
#[path = "scenarios/at_once.rs"]
mod at_once;
#[path = "scenarios/backlog.rs"]
mod backlog;
#[path = "scenarios/backstop.rs"]
mod backstop;
#[path = "scenarios/board.rs"]
mod board;
#[path = "scenarios/board_columns.rs"]
mod board_columns;
#[path = "scenarios/board_tools.rs"]
mod board_tools;
#[path = "scenarios/bot_about.rs"]
mod bot_about;
#[path = "scenarios/bot_proposals.rs"]
mod bot_proposals;
#[path = "scenarios/bot_refusals.rs"]
mod bot_refusals;
#[path = "scenarios/brief_proposals.rs"]
mod brief_proposals;
#[path = "scenarios/browser.rs"]
mod browser;
#[path = "scenarios/budgets.rs"]
mod budgets;
#[path = "scenarios/build_feature.rs"]
mod build_feature;
#[path = "scenarios/card_comments.rs"]
mod card_comments;
#[path = "scenarios/card_follows.rs"]
mod card_follows;
#[path = "scenarios/card_history.rs"]
mod card_history;
#[path = "scenarios/card_refs.rs"]
mod card_refs;
#[path = "scenarios/card_task_refs.rs"]
mod card_task_refs;
#[path = "scenarios/card_work.rs"]
mod card_work;
#[path = "scenarios/card_workflows.rs"]
mod card_workflows;
#[path = "scenarios/carrying.rs"]
mod carrying;
#[path = "scenarios/change_cards.rs"]
mod change_cards;
#[path = "scenarios/commands.rs"]
mod commands;
#[path = "scenarios/copies.rs"]
mod copies;
#[path = "scenarios/copy_turns.rs"]
mod copy_turns;
#[path = "scenarios/cut_short.rs"]
mod cut_short;
#[path = "scenarios/deleting.rs"]
mod deleting;
#[path = "scenarios/deleting_bots.rs"]
mod deleting_bots;
#[path = "scenarios/done_asks.rs"]
mod done_asks;
#[path = "scenarios/early_clients.rs"]
mod early_clients;
#[path = "scenarios/env_commands.rs"]
mod env_commands;
#[path = "scenarios/faces.rs"]
mod faces;
#[path = "scenarios/findings.rs"]
mod findings;
#[path = "scenarios/first_run.rs"]
mod first_run;
#[path = "scenarios/gates.rs"]
mod gates;
#[path = "scenarios/git.rs"]
mod git;
#[path = "scenarios/git_files.rs"]
mod git_files;
#[path = "scenarios/git_refused.rs"]
mod git_refused;
#[path = "scenarios/github.rs"]
mod github;
#[path = "scenarios/harness.rs"]
mod harness;
#[path = "scenarios/held.rs"]
mod held;
#[path = "scenarios/ignored_setup.rs"]
mod ignored_setup;
#[path = "scenarios/installing.rs"]
mod installing;
#[path = "scenarios/knowledge.rs"]
mod knowledge;
#[path = "scenarios/knowledge_looked_up.rs"]
mod knowledge_looked_up;
#[path = "scenarios/knowledge_proposals.rs"]
mod knowledge_proposals;
#[path = "scenarios/late_starts.rs"]
mod late_starts;
#[path = "scenarios/lead.rs"]
mod lead;
#[path = "scenarios/lead_overview.rs"]
mod lead_overview;
#[path = "scenarios/leads_place.rs"]
mod leads_place;
#[path = "scenarios/limits.rs"]
mod limits;
#[path = "scenarios/log.rs"]
mod log;
#[path = "scenarios/mcp.rs"]
mod mcp;
#[path = "scenarios/mcp_calls.rs"]
mod mcp_calls;
#[path = "scenarios/mcp_connect.rs"]
mod mcp_connect;
#[path = "scenarios/mcp_trust.rs"]
mod mcp_trust;
#[path = "scenarios/memories.rs"]
mod memories;
#[path = "scenarios/memories_kept_up.rs"]
mod memories_kept_up;
#[path = "scenarios/memories_whose.rs"]
mod memories_whose;
#[path = "scenarios/mentions.rs"]
mod mentions;
#[path = "scenarios/milestones.rs"]
mod milestones;
#[path = "scenarios/move_answers.rs"]
mod move_answers;
#[path = "scenarios/move_cards.rs"]
mod move_cards;
#[path = "scenarios/move_sets_off.rs"]
mod move_sets_off;
#[path = "scenarios/moved_routines.rs"]
mod moved_routines;
#[path = "scenarios/no_bot_chats.rs"]
mod no_bot_chats;
#[path = "scenarios/no_with_words.rs"]
mod no_with_words;
#[path = "scenarios/not_arriving.rs"]
mod not_arriving;
#[path = "scenarios/not_committed.rs"]
mod not_committed;
#[path = "scenarios/not_starting.rs"]
mod not_starting;
#[path = "scenarios/notes.rs"]
mod notes;
#[path = "scenarios/old_channels.rs"]
mod old_channels;
#[path = "scenarios/older_factory.rs"]
mod older_factory;
#[path = "scenarios/on_cards.rs"]
mod on_cards;
#[path = "scenarios/pause.rs"]
mod pause;
#[path = "scenarios/phone_answers.rs"]
mod phone_answers;
#[path = "scenarios/phone_pairing.rs"]
mod phone_pairing;
#[path = "scenarios/phone_reads.rs"]
mod phone_reads;
#[path = "scenarios/phone_removing.rs"]
mod phone_removing;
#[path = "scenarios/phone_writes.rs"]
mod phone_writes;
#[path = "scenarios/plans.rs"]
mod plans;
#[path = "scenarios/planted.rs"]
mod planted;
#[path = "scenarios/project_chats.rs"]
mod project_chats;
#[path = "scenarios/project_files.rs"]
mod project_files;
#[path = "scenarios/project_list.rs"]
mod project_list;
#[path = "scenarios/projects.rs"]
mod projects;
#[path = "scenarios/proposals.rs"]
mod proposals;
#[path = "scenarios/questions.rs"]
mod questions;
#[path = "scenarios/questions_to_you.rs"]
mod questions_to_you;
#[path = "scenarios/quiet_cards.rs"]
mod quiet_cards;
#[path = "scenarios/reader.rs"]
mod reader;
#[path = "scenarios/ready.rs"]
mod ready;
#[path = "scenarios/ready_cards.rs"]
mod ready_cards;
#[path = "scenarios/redaction.rs"]
mod redaction;
#[path = "scenarios/ref_names.rs"]
mod ref_names;
#[path = "scenarios/refs.rs"]
mod refs;
#[path = "scenarios/regression_proofs.rs"]
mod regression_proofs;
#[path = "scenarios/replies.rs"]
mod replies;
#[path = "scenarios/report_changes.rs"]
mod report_changes;
#[path = "scenarios/report_lifecycle.rs"]
mod report_lifecycle;
#[path = "scenarios/report_redaction.rs"]
mod report_redaction;
#[path = "scenarios/reports.rs"]
mod reports;
#[path = "scenarios/requests.rs"]
mod requests;
#[path = "scenarios/restore.rs"]
mod restore;
#[path = "scenarios/results.rs"]
mod results;
#[path = "scenarios/retros.rs"]
mod retros;
#[path = "scenarios/review7.rs"]
mod review7;
#[path = "scenarios/roll_call_ends.rs"]
mod roll_call_ends;
#[path = "scenarios/roll_call_limits.rs"]
mod roll_call_limits;
#[path = "scenarios/roll_call_openings.rs"]
mod roll_call_openings;
#[path = "scenarios/roll_calls.rs"]
mod roll_calls;
#[path = "scenarios/routine_lineage.rs"]
mod routine_lineage;
#[path = "scenarios/routine_workflows.rs"]
mod routine_workflows;
#[path = "scenarios/routines.rs"]
mod routines;
#[path = "scenarios/routines_by_hand.rs"]
mod routines_by_hand;
#[path = "scenarios/runtime_data.rs"]
mod runtime_data;
#[path = "scenarios/secret_asks.rs"]
mod secret_asks;
#[path = "scenarios/secrets.rs"]
mod secrets;
#[path = "scenarios/sessions.rs"]
mod sessions;
#[path = "scenarios/shared_folder.rs"]
mod shared_folder;
#[path = "scenarios/shell.rs"]
mod shell;
#[path = "scenarios/shown.rs"]
mod shown;
#[path = "scenarios/skill_changes.rs"]
mod skill_changes;
#[path = "scenarios/skills.rs"]
mod skills;
#[path = "scenarios/starting.rs"]
mod starting;
#[path = "scenarios/steering.rs"]
mod steering;
#[path = "scenarios/stops.rs"]
mod stops;
#[path = "scenarios/tainted.rs"]
mod tainted;
#[path = "scenarios/templates.rs"]
mod templates;
#[path = "scenarios/trust.rs"]
mod trust;
#[path = "scenarios/under_way.rs"]
mod under_way;
#[path = "scenarios/unlinking.rs"]
mod unlinking;
#[path = "scenarios/updating.rs"]
mod updating;
#[path = "scenarios/upkeep.rs"]
mod upkeep;
#[path = "scenarios/wording_check.rs"]
mod wording_check;
#[path = "scenarios/workflow_checks.rs"]
mod workflow_checks;
#[path = "scenarios/workflow_commits.rs"]
mod workflow_commits;
#[path = "scenarios/workflow_control.rs"]
mod workflow_control;
#[path = "scenarios/workflows.rs"]
mod workflows;
#[path = "scenarios/worktree_sweep.rs"]
mod worktree_sweep;
