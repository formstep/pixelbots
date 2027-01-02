# Decision index

This index identifies surviving decisions and their replacements; the records retain their
historical words. “Holds” does not accept a proposal or prove implementation or deployment.
Each record's own status still applies. There is no ADR 32 in this tree.
[AGENTS.md](../../../AGENTS.md) owns today's local-main process; runtime remote-auto-merge
exclusions and ADR 72's separate activation requirements remain.

| ADR | Current reading |
|---|---|
| [01](0001-skills-use-the-agent-skills-format.md) | This holds: skills use the Agent Skills format. |
| [02](0002-rust-style-for-forge.md) | This holds: the repository's Rust house rules govern its Rust. |
| [03](0003-jiff-for-time-and-rust-1-89.md) | This holds: use jiff and the recorded minimum Rust version. |
| [04](0004-openrouter-instead-of-xai.md) | ADR 6 replaces this: bots no longer use the OpenRouter model adapter. |
| [05](0005-board-columns-are-fixed.md) | ADRs 39 and 46 partly replace this: columns are project-defined and projects own boards. |
| [06](0006-claude-code-runs-the-bots.md) | This holds: Claude Code runs with Pixelbots tools and no model APIs; ADRs 57, 59 and future 72 qualify additional-provider work. |
| [07](0007-bots-browse-with-forge-browser.md) | This holds: browsers belong to runs and the daemon manages MCP servers. |
| [08](0008-secrets-reach-commands-never-bots.md) | This holds: secrets reach granted commands, not bots. |
| [09](0009-mcp-connections-are-kept-per-server.md) | This holds as a proposal: MCP credentials bind to one server configuration. |
| [10](0010-github-is-reached-by-forged-with-your-token.md) | This holds for 0.x: GitHub access is daemon-mediated with address-bound credentials. |
| [11](0011-forge-guarantees-its-own-git-in-a-sandboxed-run.md) | This holds: privileged Git is confined, with stated limits for best-effort external Git. |
| [12](0012-bots-search-and-edit-files-with-forges-tools.md) | This holds for 0.x: bots use Pixelbots' file tools. |
| [13](0013-which-run-moved-a-ref-is-observed.md) | This holds for 0.x: ref movement is observed, not inferred from commit trailers. |
| [14](0014-forged-commits-a-workflow-steps-work.md) | This holds for 0.x: the daemon commits workflow-step work. |
| [15](0015-a-bots-card-starts-in-ready-only-from-your-request.md) | This holds for current starts, including its tainted-move amendment; ADR 72 adds inactive scoped exceptions. |
| [16](0016-an-automation-starts-a-workflow-from-what-its-trigger-gives.md) | This holds: a routine's workflow input must match its trigger. |
| [17](0017-a-workflow-gate-is-a-step-you-approve.md) | This holds: workflow gates are explicit approval steps. |
| [18](0018-the-wording-check-reads-the-glossarys-avoid-column.md) | This holds: the wording check reads the glossary's Avoid column. |
| [19](0019-a-bots-brief-is-a-proposal-you-accept.md) | This holds: briefs are proposals accepted by the person. |
| [20](0020-a-regression-proof-runs-the-new-test-on-the-base.md) | This holds: regression proof checks the base, base with the new test, and head. |
| [21](0021-a-template-is-installed-from-a-commit-you-previewed.md) | This holds: templates are previewed and installed from a pinned commit. |
| [22](0022-first-launch-suggests-starter-bots-from-what-the-repo-holds.md) | ADR 51 partly replaces this: the selection form is gone, but starter-worker ceilings survive. |
| [23](0023-a-bots-setup-starts-only-when-you-start-it.md) | ADR 51 and card #132 replace this: individual setup interviews are retired. |
| [24](0024-a-bots-glossary-term-or-decision-is-a-proposal-you-accept.md) | This holds: glossary terms and ADRs require human acceptance. |
| [25](0025-a-retro-is-an-automation-on-a-card-coming-into-done.md) | This holds: retros use card stories; remaining proposal details are not silently accepted. |
| [26](0026-a-template-update-keeps-your-changes-file-by-file.md) | This holds: template updates preserve local changes file by file. |
| [27](0027-every-page-shows-the-work-and-folds-the-machinery.md) | ADRs 63 and 69 partly replace this: universal folding and terminal layouts are retired, but whole asks remain. |
| [28](0028-text-is-drawn-as-markdown-and-a-file-opens-in-your-app.md) | Accepted Markdown behavior holds; external-opening proposals and retired keys are not current controls. |
| [29](0029-bots-keep-the-board-and-you-read-it.md) | ADRs 38, 46 and 65 partly overtake this; archive proposals remain unaccepted. |
| [30](0030-a-file-says-its-kind-who-made-it-and-who-reads-it.md) | ADRs 55 and 67 partly overtake this; flexible knowledge-kind proposals remain unaccepted. |
| [31](0031-automations-come-first-and-may-have-a-channel-and-an-approver.md) | ADRs 40, 41, 46 and 69 partly overtake this; standing-approval proposals remain unaccepted. |
| [33](0033-a-mention-counts-in-bold-and-not-in-code.md) | This holds: formatting does not hide mentions, while code suppresses them. |
| [34](0034-no-program-gets-a-connection-that-isnt-its-own.md) | This holds: a process receives only its own connections. |
| [35](0035-a-piece-of-work-gets-a-channel-and-a-bot-works-on-several-cards.md) | ADR 46 replaces points 1–6; points 7–10 survive subject to ADR 49 and later limits. |
| [36](0036-forges-own-factory-is-in-its-repository-in-forge.md) | This holds: factory definitions stay in the repository; ADR 66 adds the dogfood layout. |
| [37](0037-bots-read-signed-in-sites-in-a-chrome-of-yours.md) | This holds: signed-in reads use the dedicated Chrome extension. |
| [38](0038-bots-make-the-changes-and-you-ask-see-answer-and-stop.md) | This holds as product direction with recorded exceptions; current controls follow ADR 69 and the app specs. |
| [39](0039-each-board-names-its-own-columns.md) | This holds: behavioral roles govern named columns, now stored with projects under ADR 46. |
| [40](0040-automations-are-called-routines.md) | This holds: automations are called routines. |
| [41](0041-the-factory-page-says-what-goes-on.md) | ADRs 58, 68 and 69 partly replace this: activity facts survive, but the old Factory screen does not. |
| [42](0042-a-phone-reaches-forge-through-a-relay-that-cant-read-it.md) | This holds: paired devices use the restricted relay contract. |
| [43](0043-bots-act-on-the-sites-you-switch-on-through-the-forge-extension.md) | This holds: actions are limited to extension sites explicitly switched on. |
| [44](0044-your-all-is-a-roll-call-that-only-reads.md) | This holds as a proposed record of the implemented read-only roll-call contract. |
| [45](0045-your-message-that-is-only-a-stop-ends-runs.md) | This holds as a proposed record of deterministic human word-stop behavior. |
| [46](0046-channels-become-projects-and-a-cards-work-stays-on-the-card.md) | This holds: projects own chats and boards, and card work stays on cards, with later routing and completion amendments. |
| [47](0047-your-message-that-names-no-bot-is-the-leads-to-answer.md) | This holds: a message addressing no bot goes to the lead. |
| [48](0048-the-lead-is-told-how-the-factory-is.md) | This holds as a proposed record of the implemented factual lead overview. |
| [49](0049-a-card-works-in-its-own-copy-of-the-repository.md) | This holds as a proposed record of card copies; ADR 72 specifies future confined execution and evidence. |
| [50](0050-travis-chat-takes-the-place-of-all.md) | Factory-chat routing and the main project hold; ADRs 51 and 58 replace its lead-specific presentation. |
| [51](0051-travis-proposes-bots-and-chats-with-single-bots-go.md) | This holds: lead-first onboarding and bot proposals replace individual bot chats and setup interviews. |
| [52](0052-projects-are-features-and-findings-go-through-the-lead.md) | This holds in accepted direction: projects are features and findings pass through the lead; ADR 67 refines memory scope. |
| [53](0053-what-waits-stands-in-the-leads-chat.md) | ADR 58 and later ADR 69/app specs amend presentation; exact daemon-authored asks remain. |
| [54](0054-a-project-is-one-page.md) | ADRs 58 and 69 amend presentation; project ownership remains. |
| [55](0055-a-project-has-files-of-its-own.md) | This holds: projects own versioned files outside Git, distinct from shared Knowledge. |
| [56](0056-your-limits-are-read-from-claude-codes-usage.md) | This holds: subscription limits come from provider tooling, not a model's account of them. |
| [57](0057-what-a-second-provider-must-prove.md) | This holds as a proposal: a second provider must satisfy its recorded isolation proofs. |
| [58](0058-places-at-the-left-and-their-views-on-top.md) | ADRs 68, 69 and current app specs partly replace this; routing and id-based bot display survive. |
| [59](0059-codex-for-dogfood.md) | This holds as a dogfood-only proposal: Codex adapter isolation, selection and bounded replay apply. |
| [60](0060-one-reader-for-names-card-numbers-and-code.md) | This holds: one reader determines names, card references and code spans. |
| [61](0061-backlog-picks.md) | This holds for the opted-in dogfood picker; other factories opt in separately and ADR 72's extensions remain inactive. |
| [62](0062-the-lead-reports-changed-work-in-quiet-batches.md) | This holds: changed-work reports are bounded, read-only and silent on failure; independent review is recorded as pending. |
| [63](0063-only-a-runs-steps-fold.md) | This holds: only run steps and associated card history fold, never an ask or failure that must be seen. |
| [64](0064-a-bot-you-tag-reads-the-chat.md) | This holds: a person's tag grants temporary chat reading, not membership. |
| [65](0065-a-finished-card-asks-once-it-is-quiet.md) | This holds: a finished card asks once quiet; future jobs and deliveries must join that check. |
| [66](0066-the-forge-that-develops-forge-is-in-its-repository.md) | This holds: dogfood lives inside the repository without touching installed app data. |
| [67](0067-a-memory-belongs-to-its-project-and-bots-keep-it-up.md) | This holds: private scoped memory, scoring and safe knowledge lookup remain; point 16 is additional work. |
| [68](0068-knowledge-and-settings-are-views-of-the-factory.md) | ADR 69/current app specs replace terminal navigation; shared factory ownership of Knowledge and settings survives. |
| [69](0069-the-mac-app-takes-the-terminal-screens-place.md) | This holds: the Mac app replaces terminal screens while CLI commands remain. |
| [70](0070-a-bot-shows-what-its-work-came-to.md) | This holds as a proposed record: a card presents its result and what was actually tried. |
| [71](0071-only-you-delete-a-project-and-nothing-brings-it-back.md) | This holds as a proposed record: deletion and erasure are human-only, including the documented bot-deletion extension. |
| [72](0072-a-factory-runs-under-its-lead-with-an-enforced-edge.md) | This holds as accepted future design only: delegation, confinement and automatic coordination remain unbuilt or inactive until separately authorized. |
| [73](0073-skill-improvements-are-proposals.md) | Proposed. Shared skill creation waits for approval and retrospectives start off. |
