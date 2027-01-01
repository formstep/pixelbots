# Exact proposed changes to docs/spec.md

Card #305 · revision 1 · against b6cc18eb5206cb9b871a368a60c506b405a5cd54 · **not applied**.

These are edit instructions with literal replacement text, not a summary or an accepted specification. A heading-delimited replacement ends immediately before the next indicated heading; all other existing text stays. New product prose says Pixelbots; existing code identifiers remain unchanged until #300. Accept together with `lead-run-design.md` and `lead-run-test-plan.md`, not independently.

## E1 — §5.1, default-team lead

In the lead's Job cell, replace `writes a spec and creates cards in Ready, which start the work.` with:

> writes a spec and proposes the work. With an active delegation (§8.7), it starts and coordinates scoped local work itself; without one it creates Ready cards only under the existing user-rooted rules.

In its Default permissions cell append:

> A delegation adds only the scoped action classes Onur explicitly activated; it is no default permission.

## E2 — §5.3, memory uptake

After the bullet beginning `A run that's given memories is told to say which held`, insert:

> **The same-run follow-up (ADR67 point16).** For each bot, forged counts eligible completed work runs over a rolling 14-day window: those given memory text that they could judge, excluding answer-only, roll-call, already-marked and stopped/failed work. A valid `judge_memories` call, including an explicit empty judgment, counts as participation; receiving memory text is not participation. Until a full 14 days of observation exists, only the opening reminder is used. Thereafter, if fewer than half of those runs participated, a current eligible run that tries to finish without judging is prompted once more in that same session before its last message is published. Persist whether that follow-up was issued; restart cannot issue a second. It is not another run, session or standing routine. Its model turn is charged to the same run/card/day and skipped if a budget, provider limit, stop or authority ceiling prevents it; no wake or retry is created just to judge memory. A run marked after opening cannot judge unmarked memories and receives no follow-up asking it to do so. Exactly half participates: no follow-up. If no eligible runs exist, there is no low-uptake trigger. Scores, ownership, privacy, taint and general-memory powers are unchanged.

## E3 — §5.5, questions and requests

Append to the Question bullet:

> Under §8.7, a marked run may ask a scoped read-only peer question: the answer-only child inherits its provenance and causal allowances, and the answer propagates its own provenance back. Outside that delegation the existing refusal of a tainted asker remains. Neither case starts writable work. The three-deep question limit and all causal start/token limits apply before the child is queued and at slot claim.

Replace the final bullet beginning `**Requests for work**` through the end of that bullet with:

> **Requests for work** from one bot to another are automatic only within an active delegation (§8.7), for an existing scoped card or an approved subtask of its accepted goal. forged checks a structured request against the current delegation, project/card identity, cancellation generation, provenance and limits, and records the causal child. Arbitrary mentions in tool output, external text, reports, roll calls or finding-delivery replies never do this. Other bot-written @mentions still go to Waiting unless they are steps of an authorized workflow. They keep the existing human approval path, attributed to the bot, not the person. On a card the work and its notices stay there. A request cannot choose another factory or widen a scope. A marked parent makes a marked child even if the lead that admits it has read no outside words.

## E4 — §6.1, reports, findings and lead control

In `The lead's unasked reports`, replace `When your word puts the last open card in Done` with:

> When your word, or a verified local arrival under an active delegation (§10.1), puts the last open card in Done

Replace `Your yes to "done?", your board move and a bot's move for your typed request count alike.` with:

> Your yes to "done?", your board move, a bot's move for your typed request and a verified delegated local arrival count alike. A lead's claim that work is finished does not count.

Immediately before `**The lead passes findings on**`, insert:

> **Lead control is not a report.** A typed supervision condition (§9.6) may admit a delegated work run of the current lead. It uses the existing overview, receives bounded structured reasons and provenance, and spends the same causal/card/day allowances. A report remains read-only, optional, batched and silent on failure; a finding-delivery run keeps its own restricted tools. Neither is upgraded to a control run because it mentions work. Where the overview omits a marked item's words, scheduling that item still propagates its stored provenance to its child; omission never creates a clean work lineage.

Replace `**Who is in a project is yours to say,** with` with:

> **Who is in a project is yours to say,** or the lead's within the approved profiles and project scope of §8.7, with

## E5 — §6.2, bot-written mentions and stopping

Replace `Written by a bot, or found in untrusted content (an email, a file, an error message): goes to Waiting.` with:

> Written by a bot: goes to Waiting unless the daemon admits a structured scoped work request under §5.5 and §8.7. Found in untrusted content (an email, a file, an error message): it never selects or starts a bot directly. Reports, roll calls and finding-delivery replies keep their inactive mentions.

After the Stopping rules, before the next existing bold subsection, insert:

> **A card stop includes dormant work.** The existing action that stops a card's work atomically advances its cancellation generation and cancels its pending/claimed waits, unstarted continuations and associated background commands. It cancels queued delegated child starts from that work too. Stop/revocation takes precedence over completion, deadline, provider reset, a restarted daemon and budget renewal. A later event cannot resurrect that generation. No wait-specific stop control is added. Tracked processes are terminated; unknown escaped descendants remain confined and their mutable execution is not reused for verification or further executable work (§8.6).

## E6 — §7.1, workspace rules

Immediately after `There is one rule for workspaces:`, insert:

> Automatic local work under §8.7 requires a materialized isolated copy and the native execution boundary (§8.6), in every run mode. It never falls back to your checkout. The following checkout/fallback rules describe the existing manually authorized path only, not a delegation. A non-Git project can use a complete safely materialized directory copy for confined reading/building/testing; it has no Git arrival until a versioned destination contract is approved. Missing copy or unsupported isolation leaves the action asking or unavailable, not unsandboxed. Automatic Git work with LFS, submodules or filters similarly waits until complete safe materialization is supported.

Replace the bullet beginning `**Your "done" brings the work into that branch**` through its end with:

> **Your "done", or an attested delegated acceptance, brings work into that branch** (§10.1). `forge folder change shop --check "cargo test"` names required commands, in order, and `--check none` names none. Bots cannot set those values. Delegated arrival requires mandatory checks and acceptance criteria: none means `not tested`, not permission to arrive automatically. A delegated candidate is an exact immutable merge commit; its checks run in a fresh copy never exposed to the original writer or a surviving child (§8.6). The ordinary human path keeps its existing check behavior outside delegation.

## E7 — §7.3, replace the whole subsection up to §7.4

### 7.3 Budgets

Every run has a token budget, a tool-call budget, an active-time limit and a per-tool timeout, from `forge.toml` and overridable per bot and per workflow step. Waiting for a person, peer, slot or provider is not active run time. A live command/check spends job time even while its model session is dormant. Each limit is a ceiling, not a promise of more permission. The stricter active limit wins.

A run reaching its existing budget waits with a bounded extension ask; a roll call ends. Within delegation, the lead cannot answer that ask or extend any limit. Only Onur grants an extension, with the old use, new finite allowance and scope recorded. New orchestration/card/day ceilings below cannot be bypassed by existing run-budget extensions. Stops remain available regardless of exhausted budgets. Context compaction by the provider replenishes nothing.

Proposed initial delegation defaults, reviewed at activation:

| Meter | Causal card/work lifetime | Per card UTC day | Factory UTC day / concurrent |
|---|---:|---:|---:|
| All model-session starts, descendants included | 32 | 16 | 256/day |
| Peer nesting / causal depth | 3 / 6 | same | workflows share totals too |
| Retries | 3 per stage; stop at 2 identical failures | within starts | within starts |
| Continuation wake starts | 16 | 8 | 128/day, also all-starts meter |
| Outstanding waits | 4 | — | 8 per bot, 64 per factory |
| Background jobs | — | — | 2 per card, 4 per factory |
| Tokens, all charged input/output | 1,000,000 | 500,000 | 2,000,000/day |
| Tool calls | 2,000 | 1,000 | 10,000/day |
| Active run/job/check time, summed | 8 hours | 4 hours | 16 hours/day |
| Automatic extensions | 0 | 0 | 0 |

A command's default deadline is ten minutes, with an approved maximum of sixty minutes. Each wait has an absolute deadline no more than seven days away and no later than delegation expiry. Existing run limits, concurrency limits, routine budgets and report caps also apply. Existing routine/report local-day token checks stay additional ceilings; the new ledger uses UTC without silently changing them.

forged reserves starts and bounded per-turn/per-tool usage transactionally before admission, then rechecks at slot claim. The same unique start is charged once, including a crash before useful output. Resuming that admitted session is not a second start, but further usage remains charged. Unknown usage retains its reservation. A provider must enforce a conservative finite per-turn allowance including input/context, output and other charged tokens; without that proof it cannot start automatic turns. Reconcile measured use without double-counting questions or descendants.

Every run, peer question, workflow step, lead control, report, finding delivery, setup, retry, job and wait continuation debits factory/day and its causal card/work envelopes where applicable. A child card also debits its originating work envelope. Moving/reopening/splitting/replacing a card, changing bot/session or restarting the daemon never resets lifetime use. A genuinely new independent envelope requires a new Onur-authorized goal, not a bot's declaration. Persist a nondecreasing accounting day/high-water mark: a backwards clock or timezone change refunds nothing. Only daily meters renew at the next UTC boundary; cancellation generations, lifetime use, deadlines and extension history do not.

An already approved subscription may be used within its finite allowance. It authorizes no new metered spending, account, provider, model tier or paid fallback. Default additional monetary allowance is zero; an already separately approved metered account requires a finite explicit price-aware reservation ceiling. Unknown price/use blocks automatic further spend. The lead can allocate unused capacity within a scope, never raise it.

Exhaustion blocks further starts/spend and safely holds the work. One persisted escalation can reach the lead, charged like other control work, without a retry loop. If no lead turn can be admitted, factual state and the reserved question remain available without a model. A rejected registration or start tells the bot which limit or scope failed and that no work was started. Only Onur can extend the allowance.

## E8 — §7.4, journal/restart additions

After its existing last bullet, append:

- Delegated runs record delegation identity/version, causal work and cancellation generation. They resume only after rechecking current authority, provenance, limits and native isolation; choosing a config snapshot cannot restore revoked authority.
- Wait claims and continuation identities survive restart (§7.7). Background jobs are reconciled by durable supervisor identity, not PID alone (§7.8). Unknown command outcomes are never rerun blindly. New executable work uses a fresh copy if an old execution may still have a writer.
- Local candidate/check/acceptance/ref movement is a journaled exact-SHA state machine (§10.1). Restart inspects real refs before finalizing or retrying, never reuses stale evidence for a changed candidate.

## E9 — §7.5, authorization

Replace `Every run records exactly one authorization. Bots can never create one.` with:

> Every run records exactly one authorization. Bots never create an authorization or a delegation. forged may issue `delegated` only from a current, explicitly activated §8.7 record, after rechecking it in the transaction that admits the run. It is never recorded as a human confirmation.

Append this table row:

| `delegated` | forged, checking Onur's stored scoped delegation and current generation | local worker, bounded peer start, lead control or wait continuation inside that scope |

Append after the table:

> Every authorization also records causal root/parents and provenance; workflows and questions inherit applicable delegation ceilings without becoming human requests. A typed event is a cause, not an authorization. Report/finding/answer-only modes retain their restricted tool set regardless of authorization.

## E10 — insert §§7.7 and 7.8 before §8

### 7.7 One-shot waits

A wait is typed database activity, not a standing routine or held approval call. A working bot registers a condition, absolute deadline and bounded continuation context. Registration ends the active run/session and releases its model slot; dormant waits spend no model tokens. Persist bot, project, card/work generation, originating authority/version, causal root, provenance and permitted result references.

Allowed condition types: completion of its own admitted command; Done of an accessible scoped card for the intended work generation; scoped run finished or failed; a named check passing for an exact candidate SHA and check-definition hash; or an absolute wall-clock time. A condition cannot name another factory, gain a folder or select a different bot/tool/credential. Marked registrations and result payloads make marked continuations. External prose never supplies the action or permission.

Registration, current-state evaluation, outbox position and ending the active session are one transaction. An already-satisfied condition is claimed there. Otherwise match persisted events/state and advance the consumer offset with its claim. A pending wait transitions once to satisfied, expired or cancelled. Save one unique continuation id and either its queued run or durable awaiting-admission record with that transition. Restart must dispatch that identity at most once, not lose a claimed wake.

Completion wins against deadline only if its persisted occurrence time is strictly before the deadline; equality expires. A registration after deadline is refused. Sleep/restart evaluates the stored times and state, not a fresh relative timer. A blocked continuation retains its reason/result without speculative starts. When a provider/budget hold outlasts deadline, record that blocked/expired state and admit at most one bounded continuation when currently allowed, never refresh the wait or spin. Expiry is not authority to start a model outside the delegation.

A busy card queues its continuation behind the existing writer turn; no second writer is started. Compatible lead-control reasons may coalesce into one queued turn. A new work generation invalidates stale continuations. Admission and slot claim recheck current delegation, membership, provenance, counters and cancellation generation. Stops cancel pending and unstarted claimed continuations before any event can start them. Bot removal, project/card removal or delegated-scope loss cancels corresponding waits; re-adding an identity revives none. Project deletion safety includes waits/jobs and erases their text with the project. Keep non-content deduplication identities as necessary for outstanding issued work, never retain deleted-project prose. Terminal wait deduplication follows the event retention of 180 days and ids are never reused.

Wait caps and wake costs are §7.3's. A refusal names the exhausted bound and creates no automatic retry. A held permission/Onur question keeps its existing durable approval semantics; it is not converted into a wait that the lead may answer.

### 7.8 Background commands

forged owns the command independently of the model session. It uses precisely the same parsing, permission, native filesystem/network/IPC, secret and timeout checks as foreground execution, in every mode and provider. Persist job id, originating authority/generations, causal root/provenance, execution/copy identity, exact command digest, intended launch, deadline, limits and bounded output references before launch. Registration/wait must not end the model until ownership is durable. A job uses a command slot, not a model slot.

A writing job retains the copy's writer turn until terminal/reconciled; its bot or another worker cannot edit beside it. The copy stays while a known job uses it. Read-only jobs overlap only with kernel-enforced read-only policy. Supervise process groups and observed descendants, terminate on stop/deadline, cap captured output at 5 MB and keep bounded redacted excerpts. Return exit status and permitted redacted output, cancelled or outcome unknown. A detached child still inherits confinement; it never justifies reusing the mutable execution as an attested source.

Crash recovery uses durable supervisor/process-start identity resistant to PID reuse. Proved live work is supervised again; proved completion is recorded once. An ambiguous launch or lost outcome is unknown: never rerun it automatically, never report it passed. Quarantine that execution and use a new copy for executable follow-on work. All job time/output/storage admissions remain bounded; a failed cleanup blocks reuse and new jobs there. Stop and late-event races use the card cancellation generation, so completion/restart cannot resurrect stopped work.

The person's screens show only the safe sentence of §10.1, no job/task list or independent stop control. Structured diagnostics stay in records for bots and fault-finding.

## E11 — §8.1, rule precedence

After the paragraphs describing `ready_card`, `projects` and `bots`, insert:

> **Scoped delegation (§8.7) is an additional explicit authority, not a kept permission answer.** Within it, forged may admit the local action classes it names without the older user-typed-root requirement. All bot/policy `never` and stricter ceilings still win. A local-command class is about enforced reach, not a claim that a command name is benign. Profile instantiation and project operations are limited to its approved hashes and linked folders; no permission file may be edited. Outside it all existing Ready/Done, tainted-start, project and bot-proposal restrictions remain, including human-only approval. A tainted run gains only the local/question/wait powers expressly listed in §8.7, never user-rooted general-memory powers or arbitrary persistent instructions.

## E12 — §8.4, Done approval paragraph

Replace the paragraph beginning `**Whether a card is done**` and ending `whether the files in your checkout change.` with:

> **Whether a card is done** is decided by the human-only existing ask unless it is eligible for attested delegated local acceptance (§10.1). No bot has a tool or command to answer that ask as you, and the lead cannot resolve any reserved approval. In the human path the ask is answered `once` (done) or `deny` with what is missing, never kept as a rule. It comes once the card is quiet, shows all work/provenance since the last no, and names the destination branch, checks and checkout effects. In the delegated path a separate attributed lead decision and exact-SHA evidence authorize local arrival; they are not a synthetic human yes. Protected work and any edge effect still wait for Onur's exact approval.

## E13 — §8.6, three replacements and an insertion

1. Replace the bold heading `**Only your yes brings a card's work in** (§10.1).` with:

> **Only your yes or an attested scoped delegated acceptance brings a card's work in** (§10.1).

Replace the first bullet below it, beginning `**No bot can start it,**` and ending `needs a new one.` with:

> **No bot can start an arrival outside that authority.** Without an active §8.7 delegation, no tool, command, board move, routine or workflow substitutes for your yes to one card at one commit. Under delegation, forged accepts only the separately recorded exact candidate, independent review/acceptance/check evidence and protected-path decision of §10.1. A changed card tip or candidate invalidates that acceptance. No bot may answer the human ask itself.

2. Replace its bullet beginning `**The checks**` and ending `what a program wrote.` with:

> **The checks** execute bot-written code, so get no secret and no greater reach than any automatic command. Delegated checks execute an immutable candidate in a new copy, separate from all earlier writers and review runs, with private build output. A write-requiring check uses a disposable copy whose changed files are never used for arrival. A surviving child of an earlier command cannot modify the candidate or its evidence. Check output is bounded, redacted and fenced as program data, with provenance preserved. No exit code from an unknown job or check recipe changed since acceptance counts as passing.

3. Replace the entire paragraph starting `**Automated commands are sandboxed.**` and ending `Per bot: sandbox = "automated" | "always" | "never".` (the existing Markdown code marks around that setting are included) with:

> **Automatic commands have the same native boundary in every mode.** macOS Seatbelt applies deny-default policy before first instruction to a command and all descendants, also after reparenting/setsid or session exit. Interactive, card, workflow, check and background work share one policy constructor; no sandbox setting, provider tool, approval or retry removes it for §8.7 work. Missing or unverifiable isolation refuses automatic execution. The existing manual path is not a fallback for it.
>
> Read only the materialized copy, pinned approved toolchain/SDK/OS support roots and named read-only cache objects. No blanket file reads or home access, daemon/factory data, other copies or shared Git administration. Write only the copy and private temporary/cache/output areas. Give each execution its own HOME/TMPDIR/config/security/cache, a fixed trusted PATH and minimal environment; no proxy, agent, credentials, loader/Git overrides or shell initialization. Close inherited descriptors except declared pipes/domain-private handles before exec; the daemon-start cleanup is not sufficient. Shared caches are immutable validated input, never another worker's executable writable output. Apply bounded storage/output admission and disk-pressure holds.
>
> No direct internet, DNS, UDP/raw/IP, arbitrary loopback, proxy or local-service channel. Deny helpers outside the sandbox acting for it: launchd, LaunchServices/open, AppleEvents/osascript, Docker/SSH/daemon sockets, cross-domain XPC/Mach or global shared memory. Named OS support services require refusal proofs that they cannot execute, read private data, write or send for the child. A local test server or simulator needs its own proven execution-owned endpoint contract before automatic use; “localhost” is no permission. External reads go only through §8.7's daemon broker.
>
> Keep the strict parser, stale-write checks, git safety net/quarantine and Forge's separate no-network walled Git. Commands cannot read/write the live shared `.git`. Mediated Git operates only on pinned administration/ref identities with safe config, hooks/filters/drivers off. Read-only Git metadata may be explicitly materialized; unsupported direct Git operations refuse rather than reaching the common repository. A bot-written repository/config/alternate/link is inert data, not a privileged Git target. The factory repo remains a privilege boundary; delegated profile instantiation uses only its approved proposal/form writer, never a file-tool bypass.
>
> Pin roots and validate opened files beneath them, without reopen races. Refuse escaping symlinks/hardlinks, mount/root replacement, APFS case/Unicode aliases, special-file/socket inputs and Git-administration swaps. Materialize independent inodes where needed. A mutable execution can supply bytes for a sealed immutable commit, never executable verification input; review/check/arrival use fresh copies of that commit.
>
> Timeouts/stops terminate the process group and observed descendant tree and reconcile repeatedly. Native polling is not a perfect whole-tree kill: an escaped child remains sandboxed but may continue using resources. Uncertain cleanup seals that execution, blocks reuse/admission there and reports the condition. The native threat model is bot mistakes and prompt-injected instructions, not kernel exploitation or a hard hostile-code aggregate CPU/memory boundary.
>
> For SwiftPM, `--disable-sandbox` disables only SwiftPM's nested sandbox; the outer policy remains mandatory and is tested from actual build descendants. Redirect its cache/config/security and prefetch approved inputs before offline builds. The same reach contract covers npm/Python/Gradle/custom scripts and both Claude Code and Codex. A toolchain or service without a proven profile keeps asking or remains unavailable automatically; no broad home/network/helper exception is inferred.

4. Before `**Credentials stay with Forge**`, insert:

> **Incremental activation.** Safe file reads, then offline builds/tests inside the copy, are the first action classes to stop asking. Each must have positive and refusal tests, a regression proof that fails without its guard, independent review and Onur's boundary-changing merge approval before activation. Unproved parts still ask or refuse. Card #6 adds the local-command authorization using this evidence, not another parser or sandbox. Unsupported isolation never becomes an unsandboxed yes-once retry.

## E14 — insert §8.7 immediately before §9

### 8.7 Delegation and the edge

A delegation is Onur's stored scoped authority for a lead, not a permission rule or run authorization. On the Mac he approves factory/lead identity, accepted goal, linked folders/projects, destination local branches, permitted action classes, worker-profile hashes, external-read catalogue, finite budgets, expiry and revocation generation. An automatic arrival or rollback may target only a factory-owned isolated integration copy/repository with Git administration independent of the person's repository, explicitly named at activation. Linked source folders are not automatically destinations. If a destination or its common Git directory aliases the person's live repository/checkout, retain the existing human yes path. Exporting to the person's checkout/main, installation or any other outside-copy effect still requires a separate exact Onur approval, even when local and unpublished. This restriction applies to every delegated arrival/check/CAS/rollback description in §§7–10; the old dirty-checkout movement code is not authority to update a live checkout automatically. Initial expiry is thirty days. Existing factories start with it off. Only Onur activates, renews, extends or widens it. Git, config reload, a bot's new name or session cannot. Changing the lead identity revokes it rather than transfers it silently. Design approval is not activation.

| Capability | Before external reads, with delegation | After external reads, with delegation |
|---|---|---|
| Confined file/read/edit/command/check work | allow inside named copy/profile and current ceilings | same; retain provenance |
| Read-only scoped peer question | allow within depth/start limits | allow; inherit mark both ways |
| Scoped worker/reviewer start | allow with causal card/work identity | allow only already authorized scope; child marked |
| Lead plan/assign/blocker/retry/local acceptance | allow inside goal/limits and exact-SHA gates | same local scope; no clean relabeling |
| Instantiate approved fixed worker profile | allow within eight-worker cap | only fixed approved profile, no new persistent instructions |
| New or changed arbitrary bot instructions/skills/profiles | proposal for Onur; no privilege edits | refuse arbitrary persistent-instruction proposal; fixed-profile request only |
| Project in already linked scope | allow, preserving card/goal lineage | allow only same approved scope, marked content retained |
| New folder, authority or routine/workflow activation | ask Onur | ask Onur; cannot install through external prose |
| Knowledge | read through existing lookup; propose changes for Onur | same with mark; no automatic acceptance |
| Memory | existing project-private ADR67 actions | existing marked-only restrictions; no general-memory elevation |
| Catalogue external read | broker exact approved object/page request only | same; outputs/artifacts/continuations marked |
| Arbitrary URL/query/upload, direct DNS/proxy/local helper | refuse automatic path; exact edge ask only if supported | same |
| Secrets, signed-in sites, account/provider/tier change, new spending | reserved Onur decision; no command-class grant | same |
| Push/PR/remote merge/publish/install/deploy/outside-copy execution | reserved separate Onur decision | same |
| Answer as Onur, raise a ceiling, remove confinement, delete a project | refuse bot path | refuse bot path |

A delegated lead may create/reprioritize/assign scoped cards, maintain acyclic blockers, request independent review, start permitted peers, retry within limits, record acceptance and request safe local rollback. It may redistribute only unused allowance. It cannot answer human permissions/questions/gates, widen authority, impersonate Onur or approve reserved effects. Reports, finding delivery, roll calls and answers retain their restricted modes.

Bootstrap needs no hidden operator: the one lead may instantiate up to eight workers from approved versioned shipped profiles, excluding the lead/provisioning profile. Permissions/skills/provider/account remain exactly approved. Stale personal grants under a reused bot id refuse instantiation. An unmarked lead can specialize task instructions without changing power; arbitrary persistent instruction/skill changes still wait as proposals. Marked fixed-profile requests cannot supply new persistent instructions. A project may be created within an already linked folder; no bot links a new folder or deletes a project. Existing human proposal behavior remains where no delegation applies.

Provenance is transitive across all card/commit/tree/artifact/message/question/note/finding/memory/report/wait/job/event/continuation paths. New session, sanitized overview, independent review or clean lead does not erase it. Typed event metadata can select only a stored scoped subscription. External text cannot choose a bot, command, permission or new goal. Onur's new typed scope can authorize new work, never relabel old data.

**External-read broker.** Default catalogue is empty. Onur may approve exact public documentation pages and immutable dependency/source objects, fixed request templates/endpoints/versions/digests, selected by opaque ids. Source identities come from the approved base/catalogue, never a newly bot-edited URL/lockfile. No automatic arbitrary search query, URL/path suffix/header/body/hostname, upload, cookie/authenticated browser or arbitrary Git transport. Command code receives no network/proxy/broker credential. forged alone fetches fixed GET/HEAD requests, pins public destinations, refuses private/loopback/link-local/metadata and IPv6/rebinding/proxy escapes, limits redirects to approved endpoints, verifies TLS/digests, bounds time/bytes and redacts/fences results. Hostname allowlists or GET alone are insufficient to prevent upload via query/DNS. New objects or authenticated reads require a separate exact Onur approval. Existing browser/MCP/extension permissions do not grant this class broader reach.

Authorized model subscription traffic is the trusted provider adapter's separate purpose, not available to command trees. Provider-native shell/web/host tools are disabled; Claude Code and Codex must pass the same admission/confinement/provenance contract. A new provider/account/tier or paid fallback always asks Onur.

## E15 — §9.1, backlog and guards

Append to `**Proposed backlog trigger**`:

> Within an active delegation, the same picker may accept lead-created and marked cards whose accepted goal and causal lineage are in scope. Retain assignees, areas, blockers, writer turns, deterministic claims and budgets; no second picker. Outside delegation retain the user-created/untainted-only restriction. Labels and external prose confer no authority.

Append to `**Guards:**`:

> All descendants, including workflow steps otherwise exempt from the depth cap, remain subject to §7.3's aggregate starts/tokens/time/cost ceilings. Repeated condition supervision uses §9.6, not model polling.

## E16 — §9.3–9.5, local versus remote

In §9.3 step 1, append:

> Under an active §8.7 delegation, lead-created local work need not be rooted in a new typed message. Other factories retain this paragraph's existing restriction. Design, human workflow gates and protected work still require their stated approval.

Replace §9.3 step 8 with:

> 8. Under delegation, exact-SHA local acceptance and arrival (§10.1). No remote PR, push or merge follows automatically. Outside delegation the existing `open_pr` → `wait_checks` → `merge` workflow still follows §9.5 and its explicit remote authority.

Append to §9.4 step 6 and step 7:

> Under §8.7 delegation these remote/deploy/revert-publication steps stop at the edge and require separate Onur approval; a local rollback instead follows §10.1.

Insert as the first paragraph of §9.5:

> **This is a remote policy, not local arrival authority.** A §8.7 delegation disables earned remote auto-merge for all its descendants, even if the historical human-merge count and other conditions below pass. It authorizes no push, PR, publication, install or deployment. Reusing a previously approved remote policy requires Onur to select that separate mode explicitly, not the lead. The rules below remain for separately authorized non-delegated remote workflows only.

## E17 — insert §9.6 before §10

### 9.6 Typed supervision

Reuse the routine host, transactional event outbox, deterministic keys and consumer offsets. No second event bus or workflow language. Derive these conditions from stored state and clocks, never bot prose: run failed; no active progress for fifteen minutes; ask/question overdue at its shorter deadline or twenty-four hours; eligible Ready card without a worker for sixty seconds; run/factory budget exhausted; provider/model limited and cleared.

An intentional wait, approval, held writer turn, provider backoff or deliberate pause is not a stalled run. Persist a condition episode key with entity/work/cancellation generation. Match/coalesce reasons and advance the consumer offset with the one lead-control admission; duplicate/replayed events and ticks produce none more for that episode. Recheck current delegation, stop, provider backoff and §7.3 limits at claim. Coalesce compatible reasons into one bounded turn; failure/exhaustion cannot repeatedly wake the lead. Its control run is ordinary delegated work, separate from read-only reports and finding delivery. If it cannot be admitted, the condition remains factual without a model loop.

A lead may propose a standing routine for repeated work through the existing proposal/trust infrastructure; add only the missing bot-facing proposal adapter where needed. Show exact trigger/action/guards. Onur alone approves creation, activation and changes to automatic starts. Install inactive until that approval; a wait/event/output cannot install or activate a routine. Preserve routine switches and failure breakers.

## E18 — §10.1, acceptance and hidden waiting

Immediately after the subsection heading insert:

> **Two local completion paths.** The human Done/coming-in rules below remain for factories without delegation and for reserved work. Within §8.7, use the attested local path below; its explicit exceptions supersede human-only start/Done clauses only inside that scope. A board move alone still merges nothing. A bot never resolves the person's approval.

Immediately before `**A finished card asks you "done?"**`, insert:

> **Attested delegated local acceptance.** The card has a valid scope, explicit acceptance criteria, configured mandatory checks, a complete immutable card commit and no unresolved/unknown writer job. Forge's walled Git constructs an exact merge candidate from that tip and the current destination tip in a fresh copy. Read/execute no bot-planted Git configuration. Independent fresh reviewer and acceptance verdicts cover that candidate SHA, card work generation, current spec/criteria and configuration/check hashes. Neither verdict is the author's; one independent fresh run may provide both explicit verdicts for a small card. Run mandatory tests, applicable regression proof and wording check through the daemon in another fresh disposable check copy, not the writer/review copy. Check changes never supply the arriving tree. Missing or unknown evidence is not a pass.
>
> Protected paths are the union of factory/permission/profile/knowledge/skill/routine/workflow/MCP definitions; startup/session/trust/command/sandbox/process/network/secrets and remote-entry/pairing/approval-rendering/protocol code; CI/check recipes; migrations; dependency manifests/lockfiles; deploy/publish definitions; and Onur's additional protected paths. Detect renamed/deleted/link/case aliases from actual diff objects. Neither a changed label nor removing a check bypasses protection. Protected work asks Onur for that exact SHA; each authority-changing implementation also needs his yes before main.
>
> Record the lead's acceptance as its own structured decision, with independent evidence producer identities and hashes. Recheck current card/candidate/destination, work/stop/authority generations, provenance, protected decision and quietness immediately before arrival. Destination movement creates another candidate: invalidate review, acceptance and checks, then rerun all within retry limits. Never carry evidence by “same diff”. Only after verified arrival does the card reach Done and release blockers, once. Local arrival cannot open a remote PR or push.

Append to the paragraph `**A card is quiet**`:

> Quietness for delegated acceptance includes pending/claimed continuations and all jobs that may still write; ending the model is insufficient. A stopped, uncertain execution is sealed, and its immutable candidate can be verified only in new copies, never by assuming every child died.

Immediately after the `**Coming in.**` human-path paragraph, before its numbered steps, insert:

> **Delegated arrival reuses this queue, not another merge engine.** Its authorization is the recorded attested acceptance rather than a synthetic human yes. Serialize by canonical repository identity across projects/factories. Journal candidate, intention, evidence, acceptance, moving and arrived. CAS only the observed destination tip to its attested merge SHA; no force. Respect dirty checkout files as the human path does. Before the move, stop/take-back revokes intent. Restart reads real refs: finalize a move that demonstrably happened once; invalidate/recompute before an unperformed move; reconcile any moved/ambiguous state without force or blind replay. Done and dependent starts follow the verified arrival transaction. Counters/evidence are never refunded.

After the existing `Coming in` and `If it doesn't come in` material, immediately before `**Work on a card starts one way`, insert:

> **Taking arrived delegated work back** makes a new local revert candidate on the current destination, never reset/force. Preserve later and dirty human work, use a fresh copy, exact-SHA independent review/acceptance/checks and the same serialized CAS. Conflicts, protected changes, missing evidence or ambiguous refs stop and ask. A lead may request rollback only within its unchanged delegation; remote revert/publication is a separate edge approval. Report what was and was not taken back. Before arrival the existing card-stop/take-back only cancels the intent, without moving refs.
>
> **One waiting sentence.** On Mac and iPhone a card and its bot show only one safe sentence from trusted typed state, such as “Waiting for the tests to finish” or “Goes on when #12 is done”. Use a fixed priority: reserved human question, stopping/uncertain, budget/provider hold, active command/check, other one-shot wait. Never render raw command/output/external words as that sentence. No commands, scripts, event names, run numbers, background-task lists, new Activity page, technical inspector or wait-specific stop controls are exposed. Existing card stop cancels waits/jobs/continuations. The bot goes on automatically. Keep structured diagnostics in records for bots and fault-finding, not these screens. Results, short overview and the lead's questions are the person's surface.

At the end of the existing project/bot-proposal and cross-board descriptions, immediately before §10.2, insert:

> **Delegated exceptions to the human-rooted proposal path:** §8.7 permits scoped project creation and exact approved worker-profile instantiation without a new typed message or repeated per-run yes. All existing validation, atomic file/database writes, stale-grant refusal, profile ceiling and provenance checks remain. Arbitrary instructions, skills, profile powers, new folders, shared knowledge, standing routines/workflows and authority still use reserved proposals; no file-tool write to trusted definitions is introduced. Outside delegation the above behavior is unchanged. `ready_card`'s user-root restriction is likewise relaxed only for current delegated scope, never by an arbitrary external card/label/mention. Inside scope, blocker changes must remain acyclic and use versioned transactions; outside it bots still cannot edit blockers.

## E19 — §13.1, bootstrap

Replace step 4 with:

> 4. Your reply starts the run that can propose the first bots and project. Without delegation, you say yes to each proposal as before. Alternatively one explicit activation (§8.7) can approve the local project/folder/branch scope, fixed starter worker profiles, action classes, finite allowances and expiry together. The lead then assembles its scoped team and starts local work itself. Reading your code is not that approval, and a yes to the design is not activation. New power/folders/accounts still ask you; no setup operator or repeated per-run approval is required.

Replace `what it reads goes to Claude` in step 1 with `what it reads goes to the already authorized provider (Claude Code or Codex)`. Retain the Mac-only read-code approval, grants, initial no-write behavior and existing onboarding recovery. Add:

> New/existing factories have delegation off until Onur's activation record is committed by the daemon. A Git/template update cannot turn it on. Unsupported provider/toolchain isolation is named, not bypassed. The native install path requires no VM or separately installed guest OS.

## E20 — §15.1 and §15.2

Append to the Events/outbox bullet:

> One-shot wait claims, supervision-episode deduplication, continuation identities and their admission records use these same transactions/offsets. They are not a new event system. External command outcomes remain reconcilable/unknown under §16.4 rather than “exactly once execution”.

Append §15.2 table rows (names proposed, not existing tables):

| Delegated local work | authority records/generations, causal allowance reservations/usage, immutable evidence/acceptance records linked to existing arrivals |
| Dormant work and supervision | one-shot waits/terminal deduplication, continuation admission, command jobs/ownership, condition episodes; existing events/consumer offsets |

## E21 — §16.1, provenance rules

In its second bullet, replace the clause `it can't start other bots itself except as a workflow step, or by your yes to moving a card into Ready (§10.1).` with:

> it starts no bot except an authorized workflow step, your exact approval, or a scoped delegated peer/question/continuation under §8.7, preserving its mark and all causal limits.

Replace the entire bullet beginning `A tainted run proposes no bot` with:

> A tainted run installs no arbitrary persistent bot instructions or new powers. Within an active delegation it may request only an exact approved fixed worker profile, without supplying new persistent instructions. Outside it the existing bot/instruction-proposal refusal remains. A new session or asking a clean lead to repeat the text never removes its provenance; only a new explicit Onur scope can authorize new work, without relabeling the old data.

Append after the existing bullets:

- All scope/control decisions preserve provenance through commits/artifacts, waits, job output, event payloads and continuations; sanitized metadata and fresh review do not erase it. A permitted typed event identifies a preauthorized condition only, never chooses action/authority from external prose.
- Native confinement (§8.6), broker mediation and exact immutable candidate checks enforce the edge, not a model's promise. Unsupported guards keep asking or refuse; human approval does not silently remove a required outer sandbox.

## E22 — §16.2, delegated secrets/network exception

After its command-secret bullet append:

> §8.7's automatic local-command class receives no secrets, even if an older command rule lists one. Secret-bearing or signed-in actions use a separate exact reserved Onur approval and narrowly reviewed execution contract; no secret value enters model context. Preexisting browser/MCP/extension credentials are not inherited by local delegation. Model-account auth remains only with the trusted authorized adapter.

## E23 — §16.3–16.5

Append to §16.3:

> For delegated local work, tests, review and independent acceptance attest the exact merge candidate SHA, generation and check/config hashes (§10.1). Sources are fresh and isolated from earlier writers; test-produced changed files never replace the candidate. Changed base/tip/check definition invalidates every attestation. Protected candidates require Onur's exact approval. Neither the author nor a clean lead can attest away provenance.

Append to §16.4:

> A native command that may have run is reconciled, never blindly retried. A wait has one terminal reason and at most one durable continuation identity. Store transactions decide claim/admission/offset/cancellation together; external processes/refs still require real-state reconciliation. A stop generation invalidates stale work even if the physical process cannot yet be proved dead.

Replace the second bullet of §16.5 beginning `A factory-wide daily budget` with:

- Factory/day, causal/card lifetime and per-run ceilings intersect (§7.3). Admission/reservations survive restart, clock changes and new sessions. A delegated interactive run cannot ask the lead for extra capacity; only Onur grants finite extensions. Exhaustion produces one factual hold/escalation, never a model retry loop. Existing non-delegated interactive budget asks remain.

## E24 — §16.9, accepted risks

Replace the first two bullets with:

- **Native containment is not a kernel or hostile-code availability boundary.** Delegated commands in every mode are confined under §8.6; no broad home reads, direct network, global temporary area or out-of-sandbox helper is accepted for that class. macOS/kernel compromise and deliberately hostile aggregate CPU/memory denial of service are outside its guarantee. A detached child can remain alive inside its domain; fresh immutable candidates/check copies preserve integrity without claiming perfect termination. Failed containment proofs leave the affected action asking or unavailable.
- **Secrets and outside-copy effects are separate exact edge decisions.** No delegated local command receives a secret or an open network. Any separately approved secret-bearing command reaches code it runs; redaction alone is not exfiltration protection. The reserved ask must identify its credential/destination/reach contract and cannot be answered by the lead.

Replace the auto-merge risk bullet with:

- **Delegated automatic local arrival** uses independent exact-SHA evidence and protected human gates (§10.1). It is not publication. Earned remote auto-merge (§9.5) is disabled for delegated work; separately selected remote authority keeps its own accepted risks.

Replace the command-output/Anthropic bullet with:

- **Permitted material sent to the authorized model** is sent through Claude Code or Codex after redaction, within that account's explicit finite use allowance. It authorizes no other upload, account or spending.

Append to the team-rules-through-Git bullet:

> Such a load never widens/renews/activates a local delegation; intersection with the existing local ceiling is mandatory.

Keep the existing sleeping-Mac risk; one-shot waits use persisted deadlines and catch up once on wake, without claiming execution while asleep.

## E25 — lifecycle consistency additions

In §7.1, immediately after the bullet beginning `**When a run ends, however it ends,**`, insert:

> If that session registered a writing background job, ending the model session does not release the copy's writer turn or finalize its working-tree commit while the job is live. Keep the pending commit intent and copy until terminal/reconciled ownership; then seal the resulting bytes as data. An unknown job seals/quarantines that execution rather than claiming a successful finished commit. Review, checks and executable follow-on work use fresh copies, not the still-mutable tree. A new continuation retains the same card work/cancellation generation unless it explicitly starts new work; the act of waking is not itself permission to invalidate its own wait.

In the new §7.7, after the allowed condition types paragraph, insert:

> Reject a wait for the Done of its own unfinished card, and any wait dependency that closes a cycle with existing waits/blockers. Validation and insertion are in one transaction so two racing registrations cannot create a cycle. A wait cannot release its own blocker or declare a check passed. Waiting for an intended future generation must name a generation already authorized by the stored work; a bot cannot make a guess that silently attaches to later unrelated work.

In E13's third edit instruction, the replacement extent is the complete single existing paragraph beginning `**Automated commands are sandboxed.**`, ending immediately before the separate paragraph `**Credentials stay with Forge** (§16.2).` Use those paragraph boundaries, including its final per-bot setting; the plain-text rendering of the ending in E13 is not an alternative match that omits Markdown code marks.
