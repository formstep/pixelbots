# #347 — whole decisions and Stop

## Contract and scope

Both apps now use one `ReadQuestion` scroll: **who/what → complete question or change → scope → answers → details**. `AskView` draws question and scope; `AskDetails` puts the asked time and mention's chat link after the answers. Approval-relevant facts, warnings, changed files, starts, rules and consequences are not optional details. The Mac no longer pins answers beside a separately scrolling question. Long choice labels wrap at the available width.

The operator's clarification replaces “every affected bot” in the original Stop acceptance text: name every active bot on the card, followed by **“Bots they asked for help stop too.”** Helpers are not guessed or separately enumerated. Stop remains available. The confirmation names the work; Keep working is Return's default and Escape's choice. Changing the named run identities or work title replaces the confirmation. Dispatch rechecks the captured scope and revision; it never adds runs silently. The existing sequential `run.cancel` calls and backend helper cancellation are unchanged.

## Ask-type audit (both apps)

Every row uses the shared order above. Phone-only restrictions and signing are unchanged. “Mac only” means that the phone shows the question and scope followed by guidance, not an approval control.

| Ask variant | Complete question / change before answers | Scope before answers | Mac | iPhone |
|---|---|---|---|---|
| Permission: command | Exact command, cwd, quoted reason | Acting as you, requesting commands, named secrets, this call | Once / deny; existing edit and More controls | Existing signed once / deny |
| Permission: file | Exact path and supplied diff | New/empty status, changed-line counts, this write/call | No approval/kept rule for missing or incomplete write | Existing incomplete-diff refusal |
| Permission: new card | Whole title, description, labels, priority | Board/column, assignee, starts, acting identity, this card | Once / deny; existing More where allowed | Existing signed once / deny |
| Permission: comment | Whole comment | Acting identity, this comment | Once / deny | Existing signed once / deny |
| Permission: move | Card and full content when starting work | From/to, board, every supplied start, acting identity, this move | Once / deny; expanded kept-rule scope remains above its choices | Existing signed once / deny |
| Permission: edit | Changed fields, previous values, description diff | Board, counts, acting identity, this edit | No approval/kept rule for incomplete description | Existing incomplete-diff refusal |
| Permission: MCP call | Server/tool identity, exact arguments, quoted reason | Connected identity, this call | Once / deny | Existing signed once / deny |
| Budget | Bot/run and reached budget | What the additional allowance covers | Go on / stop | Existing signed answers |
| Workflow gate | Workflow, run, gate, commit | This gate | Pass / stop there | Existing signed answers |
| Run start | Requester, target bot, whole requested work | Starts whom/where, model, project/folder, whose words | Start / start nothing | Existing signed answers |
| Question, with or without choices | Whole bot question; long choices follow it | What waits until the answer; no new permission implied | Choice or own words | Existing unsigned choice or own words |
| Mention | Author, place, whole mention | Acknowledgment only, no new permission | Seen / dismiss | Existing unsigned Seen / dismiss; chat link after answers |
| Finished card (all supplied branch/arrival variants) | Bot's report, files, warnings, obstructions, result previews | Merge destination/conditions, starts, routines, what stays | Existing done/missing-work answers and refusals | Existing signed done; missing work is chat, not signed denial |
| Trust: new/changed/deleted | Supplied complete diff | What bots may do, outside last commit | No yes for incomplete/unavailable diff or stale trust | Mac only |
| Proposed rule | Whole rules and destination | Rules kept for named bot in named file | Accept / reject | Mac only |
| Skill change / brief / decision / term | Supplied diff, reason, destination; avoided term names | Writes that change to that file | No approval or edit-first for incomplete/unavailable diff; stale refusal preserved | Mac only |
| MCP server start (no tools yet) | Address/command and settings | Starts server first; tools need a separate answer | Start / leave off | Mac only |
| MCP tool definitions | Tool descriptions, argument names, **supplied full input schemas** | Only these versions offered, calls still follow permissions | No approval if any schema is missing/blank; no “Your Mac shows them” placeholder | Mac only |
| Project plan | Instructions, new bots, every planned card | Rules, folder, bots and every supplied start; yes creates project/starts work | Read-to-end plus existing stale guard | Mac only; consequences remain before guidance |
| Project change | Full supplied instruction diff and changed bot list | Applies to every future run of its bots | Read-to-end plus existing stale guard | Mac only |
| New bot | Job, whole instructions | Exact supplied may/asks/never rules; starts nothing | Read-to-end plus existing stale guard | Mac only |
| Bot instructions change | Full supplied diff, destination, changed warning | Applies to every future run of the named bot | Read-to-end plus existing stale guard | Mac only |
| Read code | Named lead and folder; reads go to Claude | **A yes covers the code of later projects too** | Yes / not now, after scope | Mac only, after scope |
| Unknown kind/field | Known material only, with existing explanation | No inferred authority | No answer | No answer |

## Evidence

`apps/ios/build/347/` contains the single light/dark set, all **offscreen AppKit-hosted SwiftUI** renders, not Simulator/device or live-app evidence:

- `decision-{760,1180,402}-{dark,light}-00-top.png`, numbered `*-route.png`: successive overlapping scroll positions from question to complete choices, field and asked time. 402 is the supported iPhone width.
- `decision-*-read_code-{top,end}.png`: future-project scope before answers/guidance.
- `decision-*-brief-{top,end}.png`: truncated brief, explicit unavailable explanation, no Accept it.
- `decision-*-mcp_tools-{top,end}.png`: actual supplied schema before answers/guidance.
- `stop-{760,1180}-{dark,light}-{work,confirmation}.png`: named work and native confirmation content. Native sheet glass/buttons are only offscreen approximations.
- `tests.log`: targeted run passed — 39 UI tests (including parameterized cases), 11 text tests, 2 wire tests. Shot-only tests were skipped there.
- `pictures.log`: three shot tests, 16 width/scheme cases, passed. No Simulator, app build, installation, live daemon test, whole-suite gate or independent review was run, per the operator's per-card instructions. Those belong to the bundle.

The made-up factory's chat can show its unrelated “Pixelbots didn't answer” fixture state. That is not a live daemon result. Phone-hosted pictures use the existing offscreen answer stand-in; they do not prove Face ID or native phone rendering. Earlier #342 images are ignored build output absent from this card's checkout; no baseline image is claimed.

## Remaining boundary

The app renders the exact data already supplied, including tool schema strings. It does not reconstruct omitted changes from a current disk file, execute shell commands to obtain proof, or broaden a phone's RPC access. Truncated changes remain unavailable for approval. A future complete-content retrieval path needs an exact-ask/revision-bound backend contract; this card deliberately uses refusal where the present payload is incomplete. No backend contract or cancellation semantics changed.
