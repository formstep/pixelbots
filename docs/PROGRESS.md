# Remaining work

This is the open-work list for Pixelbots, based on [spec.md](spec.md) §§19–20.
Completed checklists and review histories live in Git. Close an item only with evidence;
implementation, tests, deployment and a live trial are different claims.
[AGENTS.md](../AGENTS.md) owns development safeguards and the local-main gate.
[The ADR index](../forge/knowledge/adr/README.md) explains which decisions still hold.

Older findings below are retained for verification, not asserted to reproduce on today's build.
Check the current code and tests before making a card, and remove a finding once its closure
has evidence. Do not infer new authority from a historical proposal or an accepted design.

## M2: Workspace

- [ ] Let a bot propose project board columns for acceptance (ADR 39); keep behavioral roles,
  Ready task protection and run-board scope unchanged.
- [ ] Finish project-file uploads: what a person sends, distinct from repository files and Knowledge.
- [ ] Resolve whether a card without an assigned bot can become a card run when named in a message,
  or whether naming it should assign the addressed bot. Current reference parsing grants no authority.
- [ ] Reconcile old “Pixelbots' line” design work: determine whether a project's chat still needs a
  human-only factual line for a card finishing, failing, stopping or being unable to start.
  The old numbered implementation step is not a definition of current behavior.

## M4: Routines and worktrees

- [ ] Supply `error_source` events from M7's Sentry integration.
- [ ] Verify workflow worktree sharing, removal and orphan sweeping end to end; the old checklist
  referred to another branch rather than proving today's behavior.
- [ ] Test the commit-caused chain depth cap and suppression of a workflow's own retriggering.
- [ ] Resolve routine-host identity: two homes on one Mac, or two Macs sharing `LocalHostName`,
  must not accidentally both fire the same factory's routines.
- [ ] Decide whether a workflow paused for a day counts toward its routine's circuit breaker;
  a paused workflow does not currently establish a failed run for that purpose.

## M5: Workflows and build-feature

- [ ] Prove intake, accepted brief, cards, isolated work, checks, review and a pull request end to end,
  including restart at step 3 without duplicated effects. The fake-model demonstration stopped short
  of the remote pull request; pushing and credentials remain separately authorized.
- [ ] Verify `pull_request` workflows end to end. Preserve the refusal of unasked checks on pull-request
  code; decide separately whether same-repository requests or an exact human approval permit them.
- [ ] Settle where a card moves as its workflow opens a pull request or finishes.
- [ ] Decide whether a design gate is conditional, how that condition is represented, and whether a
  reviewer step precedes the person's gate. A bot's prose is not a person's approval.
- [ ] Confirm workflow selection: an explicit card workflow, otherwise the factory's single card-input
  workflow, otherwise its bot. Do not silently invent per-bot workflow selection.
- [ ] Settle authority for `open_pr`, `merge` and `revert`, including the address-bound token used to push.
  Local arrival never authorizes publication.
- [ ] Decide whether trusted card routines may start from bot-created cards without a new person request;
  they already differ from direct Ready starts. Preserve provenance and trigger causality.
- [ ] Revisit the regression-proof limitations before earned remote auto-merge: a failing base asks;
  overlapping fix/test files can cause a false failure; nonzero includes compilation failure, not just
  a demonstrated assertion failure. The base, base-with-test and head checks remain mandatory.
- [ ] Decide whether glossary lint reads current or trusted Knowledge and every added line or prose only.
  No Avoid words are added by this cleanup; commands and history must not be rejected by a blanket rename rule.
- [ ] Determine the app contract for inspecting and resuming workflow attempts; do not revive a terminal tab.

## M6: Templates and retros

- [ ] Verify current app and CLI coverage for template install/update preview, permission narrowing,
  commit pinning, local-path disclosure, changed routines staying off and file-by-file conflict handling.
  The missing terminal `/update` form is no longer work to build.
- [ ] A template's `.gitattributes` can hide its files' changes in `git diff` and on GitHub; Pixelbots' own
  preview shows them. Refuse names that start with `.git` in a template? (Proposed: yes.)
- [ ] Decide whether an update should be a durable proposal rather than a preview applied immediately.
  Do not merge permission lines into rules nobody wrote.
- [ ] Decide whether briefs may be changed after creation and whether the starter lead gets a brief
  proposal rule. Acceptance of a brief still writes only the exact proposed new file.
- [ ] Finish the workflow-finished trigger. Initialization with the starter process coach now
  includes off-by-default card and weekly routines. Confirm live selection and usefulness
  separately with an approved budget. Fake runs verify plumbing only.
- [ ] Extend reviewed skill proposals beyond a single entry point to supporting resources,
  assignments and retirement. Preserve separate visibility of every file and permission.
  Evaluation currently scores supplied observations. Decide how to capture paired runs
  automatically within an approved budget and check external pins in scheduled audits.
- [ ] Define a retro's numbered proposal, how an accepted change opens the supported control, and what
  inviting the bots concerned asks. Do not assume obsolete skill/bot forms exist.
- [ ] Prove fresh-repository onboarding to a working team and glossary in under twenty minutes,
  installation with a whole preview and routines off, and a retro's actionable proposal.

## M7: Incident repair with your merge

- [ ] Complete the Sentry source and structured INC-n incident records.
- [ ] Connect regression proof, a person-merged PR, deployment observation and a revert proposal.
- [ ] In staging, seed an error, prove the new test fails on the base and passes on the head,
  then inject a post-merge spike and obtain a revert proposal within five minutes.

## M8: Earned autonomy

- [ ] Implement every spec §9.5 rule, one auto-revert per incident, watch-time power assertion,
  caps and kill switch. This remote policy is distinct from this repository's local-main workflow.
- [ ] Prove a qualifying fix auto-merges, a migration change asks the person, and a bad deployment
  auto-reverts exactly once with an audit trail.
- [ ] Keep earned remote auto-merge off for delegated descendants under ADR 72.

## GA: Hardening and acceptance

- [ ] Finish process recovery after a killed daemon, including commands, checks and provider sessions.
  The ignored `a_killed_forgeds_check_command_is_stopped_when_forged_starts` scenario needs evidence.
- [ ] Keep chaos tests across tool and workflow boundaries, including no duplicated effects.
  Once a schema is released, retain a real database fixture and test its migration; never edit a released migration.
- [ ] Deliver signed and notarized releases and supported upgrade/rollback commands.
- [ ] Implement 180-day event retention without breaking accounting, provenance or audit requirements.
- [ ] Decide which documentation 1.0 needs; finish template guidance and walk the current Mac controls,
  GitHub, MCP sign-in, browser and snapshot restore as the guide describes.
- [ ] Rebuild the §20 acceptance inventory against current apps. Do not reuse terminal screenshots or
  completed pass counts as proof. Retain authorization, confinement, exact asks, no duplicate calls,
  routine host/breaker, redaction, worktree and remote-workflow acceptance criteria.
- [ ] Resolve what the provider's terms permit before distributing to other people (ADR 6).

## iPhone: incomplete or unproved

The phone is additional work, not a 1.0 requirement. Its contracts are in
[spec-ios.md](spec-ios.md) and [spec-relay.md](spec-relay.md).
The relay was deployed on Onur's Cloudflare account on 2026-12-31; it is not awaiting a first deploy.

- [ ] Prove pairing and read access with Onur's real phone from another network.
- [ ] Try writing, Stop, mention dismissal and app lock on that phone, not only fixtures or a Simulator.
- [ ] Try signed answers with the real Secure Enclave and Face ID; live relay tests do not prove them.
- [ ] Finish notifications, persisted data/Forget behavior, remaining phone pages and Phones settings.
- [ ] Finish supported picture flows; result pictures do not grant repository-file or Knowledge access.
- [ ] Finish self-hosting, relay migration, the twelve-month policy and readiness for other users.
- [ ] Supply app identifiers and Apple Developer enrollment where needed; keep notification content private.
- [ ] Review the phone Results and signed Done contract from #329. It lists completed results in Done
  and permits bounded pending-Done previews with explicit factory scope. Done yes is signed under the
  existing answers switch; not-done is card chat. Verify revalidated arrival acceptance, cache expiry,
  overflow and result-count bounds. The operator, not Onur, authorized the branch-only change to the
  obsolete Swift deny test for exactly `result.list` and `result.picture`; commit `9dbaaca6` and its run
  report attributed that authorization to Onur incorrectly. Onur has not approved that test change.
  Local integration follows AGENTS; installation and activation are not authorized by it.

## Accepted future design, inactive authority

ADR 72 was accepted as design, not as implementation, installation, spending or activation.
Existing factories keep new authority off. Each activation of #306–#326 needs Onur's separate yes.
The command, provenance, secret, human-acceptance and remote-effect restrictions remain in force.
Its historical body retains the approval wording of its date; AGENTS describes today's reviewed,
fully checked local-main process.

- [ ] After #300's rename, #306–#308 and existing #6 must prove native command confinement,
  immutable inputs, mediated public reads and no ambient network or helper escape.
- [ ] #309–#312 must add scoped lead authority, durable daily accounting, bounded continuations and starts.
  #310 must prove both providers' meters and holds; unreported usage has no established hard ceiling.
  Automatic metered spending stays off without a genuine cost bound.
- [ ] #324 then #326 must implement durable waits and background commands, with immutable outcomes,
  separately held deliveries and pinned writing turns until reconciliation.
- [ ] #313/#314 must provide bounded supervision and recovery without upgrading overview, findings or reports.
- [ ] #316/#317 must seal exact candidates, obtain fresh independent evidence and serialize safe local arrival
  and checked reverts. Protected effects, destination refs and crash reconciliation need explicit treatment.
- [ ] #315 must reuse accepted fixed worker profiles, not create arbitrary persistent authority.
- [ ] #318 must implement only ADR 67 point 16's low-uptake memory-judgment follow-up, with the eligible
  population and two-week measurement window settled before measurement.
- [ ] #319/#320 app screens require separate design; #321/#322 QA/review do not replace each card's gate.
  #323 is a separately approved real-model trial after fake rehearsal.

## Follow-ups: safety and correctness

### Commands, processes and sessions

- Recheck cleanup after normal command exit: descendants that detached and hold no output can survive.
  Cancellation cleanup cannot find a child that left the groups and lost its parent before observation.
  Preserve pid/start-time identity checks and report anything that could not be stopped.
- Persist command/check process identity across daemon crashes, reap only matching owned groups at startup,
  and wait for the old provider before resuming the same session. Never signal a reused pid or unrelated process.
  ADR 72's jobs and reconciliation must share this recovery rather than replay unknown effects.
- Verify that the prior provider's late transcript writes cannot corrupt a resumed session and that bridge
  cleanup covers wrappers that do not `exec`. Audit the gap after the final provider result before transcript flush.
- Verify startup descriptor closure and ADR 34's spawn lock also cover HTTP/TLS connections; inherited-fd
  fixes are not evidence that every newly opened descriptor is covered.
- Test held-answer races: a session dying before taking an answer, an answer arriving at close, and a provider
  dying with a tool in flight. Avoid asking the same budget twice or turning a recoverable interruption into failure.
- Bound idle held provider processes, account for compaction/side-call usage, remove obsolete session folders,
  and decide whether ten quiet minutes after startup should be reported. Provider run replay remains unfinished.
- Recheck `prepare` claiming running too early, shared cancellation tokens on suspension, detached limit timers,
  dropped in-flight calls on quit, the ten-second `ANNOUNCED` fallback and silent unknown-id fallbacks.
- Commands wrapped with `env`, `xargs` or another program must not bypass intended Git/product-command checks.
  Keep `env` requests unkeepable and restricted; ordinary read commands must not gain whole-Mac read authority.
- A normal command's network and socket reach is not a worktree boundary. Under today's interactive exception,
  an allowed command can reach the daemon socket or data as the person. ADR 72 replaces that exception only
  for its future automatic class; do not claim it is fixed before confinement and activation.
- Check closed-pipe CLI output (`pixelbots status | head -1`), bad-folder diagnostics and the transcript's private mode.

### Git confinement, snapshots and restore

These are older limits and questions to recheck against spec §8.6 before calling them fixed.
Existing refusals remain even if a new implementation could be more permissive.

- Forced Git settings are computed before a command line. A config edited or repository introduced within
  that line, a repository visible only after switching branches, or racing pipeline segments can escape that
  initial inventory. A script's diff in an undiscovered repository may run its `diff.external`.
- Audit linked `.git` paths, non-UTF-8 driver names, deeply unreadable includes, empty remote names in includes,
  `man.viewer` helpers and hidden programs in repository configuration. Best-effort external Git is not the
  same guarantee as daemon-owned walled Git (ADR 11).
- Track worktree HEADs and tag reflogs as well as branch reflogs. Preserve index-only content, detached commits,
  old tips erased by later branch deletion, annotated tags and tree tags, and refs hidden by case-folding collisions.
  A missing object must not silently remove the safety guarantee.
- Recheck destructive classification of forced branch changes and `update-ref`; old-style remotes and submodule
  fetches need their own configuration checks. Large tag sets must not exceed ARG_MAX without a safe refusal.
- Inspect configured forced/mirror pushes, protected snapshot refspecs and whether snapshots can be pushed by
  hash. Decide separately on LFS files, forced submodule operations and `core.worktree` outside the project.
- Git programs and protocols stay constrained. Decide any additional wall for bot Git as its own change;
  do not enable arbitrary helpers, local planted repositories, custom strategies or filters incidentally.
- Restore must handle concurrent runs, worktree removal and detached commits safely. Test a run starting during
  restore; do not move a branch checked out elsewhere unnoticed. Ref attribution across factories sharing a
  repository, URL pushes and concurrent person commits needs a causal rather than guessed answer.
- Persist pending snapshots so a crash between saving a ref and its database row does not orphan the recovery.
  Clean pending refs safely on timeout or crash; own the Git stdin writer task. Check unsupported plain stash entries.
- Recheck case-insensitive packed/loose ref collisions before GC, including tags fetched without explicit names.
  Preserve the documented accepted reflog-old-side and broken-newest-stash limits until deliberately changed.
- `is_clean` doesn't honour `status.showUntrackedFiles`, so a repository that hides untracked files may count as clean.
- Sandbox Git writes allow only proven Git state. Bisect, sparse checkout, submodule and worktree administration
  fail closed until their paths are shown safe. A planted rebase/sequencer `exec` must not later execute outside
  confinement when the person continues it.
- Audit plant scanning for newline names, external/dangling links, existing HEAD files, ACL/immutable flags,
  default quarantine permissions, async blocking and costs over large dependency/build trees. A scan failure
  stops commands; it must never silently proceed. Quarantine retention and unlocking need a supported explanation.
- Daemon Git at a project's own path, AUTOSTASH restoration, Git upgrades and an unwalled `git --exec-path`
  need verification. Linked-worktree and reftable cleanup failures must remain safe.
- Configuration includes for other folders can cause false refusals or extra remote display; submodule remote
  pruning can be missed; `url.https:.insteadOf` can unexpectedly disable HTTPS. Keep these compatibility limits
  distinct from authority expansions.
- Factory trust remembers formerly linked repositories, but a deleted worktree can lose the evidence of that
  relationship. Do not re-trust a bot-controlled last commit because a folder vanished.
- Check temporary-worktree tests refuse to continue if a fake Git was rejected rather than contacting GitHub
  with a made-up credential. AGENTS forbids such test worktree locations.

### Secrets and redaction

- The `.env` redaction-oracle finding remains unresolved: a bot can write a found value assembled from surrounding
  text and a guessed prefix, then infer another found value from what is hidden. Kept secrets have separate
  protections. Decide whether to exclude bot-written `.env` values, use name-based discovery or accept this limit.
- Recheck truncation before redaction, which can expose a partial secret across the cut; Debug-escaped errors;
  unredacted resume arguments; literal-only clearing in unreadable commands and refusal rules; and denial of an
  unreadable ask. Never hide the exact authorization boundary merely to make the display shorter.
- A kept secret inside the program's name needs an explicit refusal decision. Cross-word secrets already have
  stricter rules; found values must not let a bot arbitrarily ban program names. Verify deny-only asks expose no
  answer the server will refuse, including automated-run “always” and secret-crossing “once”.
- Redaction currently learns project-root `.env` files; nested files and malformed/multiline quoting need an explicit
  scope. Lines under eight characters are not independently redacted. Large value sets and repeated redactor
  construction have performance costs; do not change secrecy to optimize them.
- Redact MCP stderr and ensure removed grants do not make previously learned secrets public after restart.
  Refuse short stored values supplied outside the setter if they violate the setter's rules.
- Recheck credential-name matching for `*_PAT`, `*_DSN`, `DATABASE_URL` and `PASSPHRASE`, and exclude
  `GIT_CONFIG_KEY_<n>` setting names without weakening actual secret-name tests.
- Decide whether to reserve secret names such as `PATH`, `HOME`, `USER`, `LOGNAME`, `LANG` and `TMPDIR`.
  Existing `CI`/`GIT_` denials and grant-only setting remain. A missing secret stops the line, only its granted
  segment receives it, and a tainted ask is once-only. Values never return from secret controls.
- Model-authored replies, arguments and summaries may repeat a secret typed directly in chat; screenshots cannot
  be text-redacted. Do not imply redacted inputs guarantee redacted model-authored outputs or pixels.
- Review display matching for human-edited commands containing found values; one found value must not become
  an oracle for another. Granting secrets through the UI rather than `bot.toml` is separate authority work.

### MCP and browser

- Verify credential refresh/disconnect races, including the check after taking a connection slot lock; a revoked
  connection must not send one last request or be recreated by refresh. Bind credentials to exact server settings.
- Show local-server argv unambiguously rather than joining words with spaces. Reconcile live instances after entry
  changes/removal and prevent new instances after stop. Keep exact tool-version approval and changed-tool refusal.
- Confirm unsupported MCP protocol versions remain refused until the SDK's tool-retention behavior is safe.
  A new server may need server-only then tool-version asks; tools accepted mid-session are offered next session.
- `clean` keeps `\n`, so a server's error can print lines that look like Pixelbots' own.
- Distinguish Pixelbots' own MCP transport refusals from untrusted server errors when marking provenance.
  Make redaction-store construction canonical, and test unknown-field refusals and nonterminal confirmations.
- Verify remote OAuth callbacks listen only on loopback with closed stdin and that reconnect failures have a clear
  supported action. The running instance's state is not proof of persisted status/error fields in the schematic schema.
- Own Chrome's reader/writer tasks and limit any temporary allowed-host exception to the intended load.
  Recheck first non-navigation commands, browser closure for interrupted runs and context/proxy isolation.
- After a Chrome update, use the idle localhost test to detect new background network features. Investigate with
  a proxy probe and disable the feature rather than weakening the taint assertion. Context download denials remain
  even if headless Chrome already blocks them; add a discriminating test if Chrome begins allowing downloads.
- Preserve extension site scope: only listed reads and explicitly switched-on actions, including the documented
  tainted-run exception. Installation or enabling a site still needs the person's separate action.
- Recheck pages navigating to HTTP 204 that take the full read timeout.

### Provenance, knowledge and proposals

- Audit transitive marks through messages, comments, cards, notes, peer answers, project-file versions and workflow
  output. Repository-file writes by marked runs are an older coverage question, not permission to remove existing
  marks. The clean lead, an overview, a new session or review must not launder provenance.
- What another bot wrote isn't marked as such everywhere: a workflow step's output, and bots' messages in a
  channel's history, reach the next bot without the fence that notes and web pages get, so a message that holds
  "you: …" could pass for yours. Fence them? (Proposed: yes.) This is about who wrote it, not about outside content.
- A file ask shows the path the model wrote, not the real one.
- Tainted runs keep once-only answers and ask before outside effects under spec §16.1; they currently cannot call
  `ask_bot`. Existing program rules and MCP asking are not a complete network confinement guarantee.
- Cards remain marked after replacing their prose. Memory has no trust button under ADR 67: numbers are given
  until read. Do not resurrect the old manual memory-add/delete workaround. Whether a human card-trust operation
  should exist is still undecided, not an implementation task accepted here.
- Recheck shell-output mentions versus requests from future mail/error sources. Stored human-only output stays
  hidden until shared and neither recording nor sharing it starts work. New messages to old bot chats stay refused.
- Preserve note delivery on the next completed run, retry on other endings, the twenty-note capacity and ten-note
  delivery bound. Decide whether old notes expire. Answer-only peers still cannot run commands, save memory,
  leave notes or propose changes; depth and shared budgets remain.
- Check that every note/question recipient restriction is canonical. Keep private memory ownership, project/general
  restrictions, numeric-lookup marking, replacement/drop/judgment restrictions, scoring, capacity and erasure.
  ADR 67 point 16 is the only additional memory feature in ADR 72's plan.
- Test acceptance/rejection races deterministically for skill rewrites and shared rules, as already done for briefs;
  a rejection winning the factory-file lock must prevent a later write. Preserve exact-version stale checks.
- Keep knowledge safe-path lookup and human acceptance for terms, decisions, briefs and skill changes. Project
  files remain distinct, outside Git, versioned with inherited marks. No cleanup of names grants new write authority.
- Recheck unreadable guarded files being shown as deleted, case-colliding policy filenames, and trust asks lacking
  a useful diff. Guarded legacy channel/board files may still stop a factory even though projects now own the data.
- Decide whether proposals need separate APIs as well as approval APIs, and whether memory should ever be
  config-optional; neither question authorizes changing their current refusal rules.

### Board, routines and external effects

- Test write-side backstops for comments, skill folder checks and Ready starts independently of earlier gates.
  A card changing between decision and write must not start unintended work or leave an unauthorized comment.
- Keep Ready task ownership, tainted starting-move restrictions, `never` precedence, policy ceilings, rechecking
  edited commands, exact acceptance and no force/no push. Existing trusted routines can react to bot card changes;
  that is distinct from delegated control and must be shown in any starting-move ask.
- Verify workflow quietness includes all work before asking Done; future jobs, waits and delivery must join it.
  A move to Done is not implicit branch integration. Refuse stale acceptance rather than merging a newer candidate.
- Reserve outstanding use when admitting bursts of routine work; counting only spent tokens can oversubscribe
  the day. ADR 72 #310 handles durable automatic accounting, not an undocumented widening now.
- Recheck routine shutdown/drain races, nonfiring self-`run_finished` routines and depth-three peer restrictions.
- Recheck GitHub large responses, rate-limit waits, refused fetches tripping breakers, shared repository cursors,
  reopen-at-same-SHA keys, cursor retention on disconnect and pagination of required checks.
- Audit runtime `never_paths` before remote auto-merge: nested Git, runner, browser proxy, session-start helpers,
  limits and factory-relative bot/policy paths must not be omitted. Updating this documentation changes no rule.
- Consider synced writes for local settings, graceful startup with one broken factory, read-only database failure
  diagnostics and refusal of empty `FORGE_HOME`. These were proposed safeguards, not accepted behavior changes.

## Follow-ups: maintainability and test evidence

- Consolidate board write models, stale-task wording, work-field definitions, run request ancestry and typed reasons
  a card cannot start. Remove optional fields whose presence is only guessed. Keep behavior and refusals unchanged.
- Consolidate RPC/tool proposal writers, approval assembly, `StoredPermissionAsk` groups and canonical recipient
  checks. Prefer typed states for approvals, marks, notes, memory origin, events and wire variants; avoid silent
  corrupt-row defaults. `SkillChangeAsk.skill` should carry validated path proof.
- Review repeated Git classification, option parsing/generation and configuration policies before optimizing them.
  Read only changed reflogs where safe; do not trade snapshot coverage for speed. Regenerate the option table
  after Git upgrades and review skipped manual lines, borrowed overrides and numeric options.
- Review blocking filesystem/Git/plant work on async tasks, unowned tasks, silent cleanup failures, boolean modes,
  placeholders and the growing fake-provider switches. Keep SQL, protocol conversion and domain rules in their layers.
- Recheck streamed-reply cleanup cost, trailing whitespace and the unproved `session_ended()` guard. Reply numbers
  remain the identity mechanism; do not infer ordering from message text.
- Recheck duplicated scenario fixtures and weak probes, including tests asserting only environments rather than
  proving helper programs never execute. Refusal toggles must demonstrably fail, not merely run a passing corpus.
- Known coverage gaps include the comment write-side check, skill-write folder check, Ready write-side backstops,
  workflow retrigger suppression, between-command plant tracking and the workflow-completion race after commits.
  A timed scenario failing to hit a race is not a proof that its check is unnecessary.
- Retain unproved restore and legacy shell-record refusal coverage until audited, even though shell controls are gone.
- Investigate intermittent Chrome startup/no-reply/`ERR_ABORTED`, clean-answer browser closure and MCP endless-ask
  hang-up failures if they recur. Read timeout event diagnostics and sample the stuck Chrome before calling them flakes.
  The session-token test must observe closure, not weaken either valid “session ended” refusal.
- Add cost-per-run accounting with a provider/model price table and a blob store with paging for large outputs;
  truncating to first/last 16 KiB does not retain the missing content.
- Recheck whether the fake provider should echo transcript author prefixes, whether `FactorySummary` duplicates
  degraded state, and whether doctor's checks need typed constructors. Old terminal layout refactors are not work.
- Compare current schema and method names with schematic spec tables; do not rename working columns merely to
  match an outdated appendix. Search asks currently authorize reading the folder, not just matching the pattern;
  showing the pattern would require an explicit display contract.

## Decisions and resources still needed

These are questions, not permission for a bot to choose or act.

- Onur must approve pushes, installs, deployments, live-model trials, new spending and activation separately.
  Reviewed, fully checked local-main integration follows AGENTS and does not wait for another blanket approval.
- Choose the scope and standing policy before installing automatic backlog picks in another factory (ADR 61).
- Supply a GitHub repository/token for remote workflow trials, a remote OAuth MCP server for a live connection
  trial, and a Sentry project/staging environment for M7. Credentials remain address-bound and outside bot text.
- Supply Apple Developer signing/notarization credentials and decide publication/provider terms before distribution.
- Decide remaining template/retro/workflow questions above, proposed archive/knowledge-kind/standing-approval
  extensions in ADRs 28–31, and whether historical starter-profile ceilings should change. Current factory bot ids
  do not mechanically replace shipped fixture ids. Any new bot instruction or permission change needs Onur's acceptance.
- Reconcile spec §21's old auto-merge, sandbox and merger questions with accepted but inactive ADR 72; its named
  implementation cards own the remaining mechanisms. Do not treat the old blanket alternatives as activation approval.

## Nice to have, explicitly undecided

After 1.0, consider community templates/plugins and a marketplace. Decide whether these are the same concept,
what a bundle may contain, and how stranger-authored extensions could avoid widening authority.
No plugin pages, new integration powers or registry are accepted by this list.
An insights page is also undecided: choose useful metrics and time ranges before designing one.
