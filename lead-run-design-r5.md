# Pixelbots: a factory runs under its lead

Design for card #305 · revision 5 · 2026-12-31 · **Proposed, not permission to build or enable it**

## One page for Onur

### What bots do by themselves
Bots read, change, build, test and check work. The lead starts teammates and continues runs within the factory’s daily allowance. Work arrives where you chose.

### What still asks you
Publishing, pushing, spending, secrets, new access, outside effects and changes to what bots may do. iPhone and Mac simulator work keeps asking until proven safe.

### What stops them running away
One daily allowance covers the whole factory; new cards add nothing. Only you raise it. Card limits catch loops, not attempts to evade them. Stop ends a card and everything it started. Pause the project to prevent further automatic work on the subject until you resume it. Three running bots may add three million new tokens; unreported use has no proven ceiling.

### What you’ll see
Questions and answers in chat: several may wait, one shown at a time. Results have their own place. Screens are designed separately.

### Choices — recommendations
1. **Start with the Mac’s protection?** Yes; unproven tools keep asking.
2. **Where should work arrive?** New projects automatically; existing repositories on the factory’s branch unless you choose yours. Your choice here stays.
3. **Approve usual package sources and language manuals once?** Yes; new package names ask once, not each version.
4. **Accept the stated overrun for your existing subscription?** Yes, explicitly; automatic metered spending stays off without a separate hard bound.

## Status and attribution

Unnumbered ADR draft: `a-factory-runs-under-its-lead-with-an-enforced-edge`. **Onur decided the goal and the edge:** free inside the copy; publishing, spending, secrets, effects outside it and changes to what bots may do still ask. AGENTS.md records his checked local-main choice here, 2026-12-30. The operator relays Onur’s 18:07 direction: person questions/answers in chat, several pending but one shown at a time; Results have a separate place. Other mechanisms are recommendations, not Onur decisions.

**Revision 5 follows the operator’s simpler recommendation, not a new approval from Onur.** It withdraws revision 4’s accepted-goal issuance, lifetime goal envelopes, one-goal queue and whole-goal/sibling stop. The enforced aggregate is the factory/day ledger; card limits are operational loop brakes, not an anti-evasion boundary. Stop covers the card’s recorded causal descendants, not its subject; a person-controlled project pause prevents automatic work in that project. No daemon or model must decide whether two goals mean the same thing. These three rules replace every stronger goal-recreation promise in earlier drafts.

No implementation, activation, installation, paid trial or protected-main approval follows. Proposal tools are absent; the operator will transcribe accepted ADR/spec text after Onur’s explicit yes. That is not a claim of formal submission or a general ADR24 exception. The same four `lead-run-*.md` files remain the deliverables; code names stay until #300. Exact edits and detailed future proofs are in the companion spec/test files; historical source evidence is separate.

## Proposed ADR

### 1. Vocabulary and edge

A factory is the team and shared definitions. A project is work with chat/board; projects may share a folder. A card’s worktree is not itself a security boundary. Run is one bot execution for one request; Session is its provider process; Step is a saved model/tool call. The glossary’s obsolete codebase/path Project row should be removed through acceptance, not silently redefined.

**Inside the copy** means permitted objects in an enforced execution domain: materialized copy, pinned read-only OS/toolchain roots and validated immutable caches; writes only to the copy and private temporary/cache/output areas. No home, other project/copy, secrets, live factory definitions, daemon data or shared Git administration. Passing permitted material to the already authorized model is existing model use, not command upload permission.

**The edge** includes all other access/effects, identity/authority/shared-knowledge changes and new spending. Broker reads and integrator movement are separately authorized daemon purposes, never ambient command powers. A chosen local destination does not become part of the command sandbox.

Proposed glossary entries, pending human acceptance: **delegation** = stored scoped revocable lead authority, distinct from rule/grant/run authorization; **wait** = durable typed one-shot condition with a deadline and at most one continuation; **background command** = daemon-owned command outliving a model session. Wait **condition outcome** and **continuation delivery** are different fields. No new accepted-goal/budget-root term is proposed.

### 2. One command boundary, every mode and provider

Recommend tightening macOS Seatbelt first, not a VM. Reuse parser, permission ceilings, file tools, Git safety and sandbox. One constructor covers interactive/card/routine/workflow/check/background commands, Claude Code/Codex, arbitrary languages and descendants. No setting, approval, provider shell or retry removes the automatic class’s mandatory outer policy. Missing/unverified isolation refuses launch; outside operations need separate reviewed reserved contracts, never fallback.

Deny-default before first instruction, inherited through fork/exec/setsid/reparenting. Pin copy/toolchain/SDK/library/required OS-support and immutable-cache roots; no blanket reads or home/global-temp grants. Private HOME/TMPDIR/config/security/cache/output; trusted PATH and minimal environment. Strip proxy/agent/provider/credential/loader/Git overrides and shell startup. Close all undeclared descriptors at every exec, including concurrent-open races; no host file, daemon token/socket, terminal or credential socket leaks. Bound/redact output; admit storage under disk-pressure policy.

No direct IPv4/IPv6/DNS/UDP/raw/multicast/proxy/arbitrary loopback/listener. Deny outside helpers: launchd/open/AppleEvents/osascript, Docker/agent/daemon sockets, cross-domain Mach/XPC/shared memory. Name only OS-support services proven unable to act outside for a child. Test servers/simulators require execution-owned endpoint contracts with rebinding/replacement refusal. **Mac/iPhone simulator work keeps asking until proven.** Library-only tests may qualify sooner; unsupported toolchains stay unavailable automatically or use the existing separate explicit path.

Commands cannot access common `.git`. Reuse mediated walled Git/parser/no-network/safe environment/quarantine/hooks-filters-drivers refusal, pinning repository/common-dir/ref identities. Planted config/alternates/hooks/links/nested repositories cannot steer host Git. Materialize bounded read-only metadata or mediate it; unsupported direct Git refuses. Only the integrator reaches authorized destination refs.

Validate opened objects beneath pinned roots without canonicalize-then-reopen races. Refuse escaping links/hardlinks/root or mount swaps/case-Unicode aliases/special files/Git-admin swaps; use independent inodes and stale-write checks. Mutable trees supply sealed commit bytes, never executable verification input. Review/check/integration use fresh isolated copies/private outputs.

SwiftPM `--disable-sandbox` removes only its nested policy. Keep the outer boundary, private caches/config/security, broker prefetch and offline build; test an actual build descendant’s file/network/helper refusals. Same contract for npm/Python/Gradle/custom scripts and both providers.

Stop/deadline terminate tracked groups/descendants and reconcile. Polling is not perfect whole-tree kill: an unseen child stays confined but may consume resources. Quarantine uncertain domains, pin copies, block reuse/new jobs and report uncertainty. Sealed commits and fresh verification protect integrity despite missed children. Kernel attacks and hard hostile-code aggregate CPU/memory availability are not promised.

### 3. External reads: one activation, not one yes per version

Ship a reviewed versioned read-source policy with proven adapters for common registries (crates.io/npm/PyPI/Maven Central/NuGet) and public manuals for languages in use. Exact endpoint/CDN/redirect/format/resource rules belong to adapters; unproven adapters stay inactive. SwiftPM without approved registry uses named public package repositories, not arbitrary GitHub transport. Non-Swift/Rust projects can start offline or with a proven adapter.

One activation yes covers policy version, selected manuals, initial package identities/transitive closure and future releases of those identities from those sources. Preview the resolved identity set before fetching if the lock is incomplete. Bot URLs/checksums grant nothing. Broker independently resolves canonical metadata/version/digest/artifact. Requests select opaque approved package/release/page ids; manual pages come from a bounded independently loaded index, not arbitrary paths/search.

Lead chooses versions of approved identities. **New package identities ask Onur once as a set**, including new transitives; future versions do not. Example: updating approved PyPI `requests` needs review/tests but no read yes; adding `httpx` plus new transitives gives one package-set ask. Denial is remembered, not retried for each version. A later release adding another identity needs one new-set ask or a supported release. New registry/repository/credential/reach/policy still asks. Ordinary approved-version manifest/lock edits are not blanket protected; source/credential/reach/check/authority changes remain protected.

Only the daemon broker performs fixed public GET/HEAD templates, no body/cookies/authenticated browser/arbitrary Git. Commands get no network/proxy/general GET/broker credential. No workspace-derived URL/query/suffix/header/hostname. Pin public TLS destinations; reject private/loopback/link-local/metadata IPs, rebinding, proxies and redirect escape; bound bytes/depth/time. Metadata links must satisfy reviewed templates/identity/digest. Never probe an unapproved proposed package name first. Fixed refresh is independent of workspace prose. Approved-object selection/timing remains observable; zero-bit disclosure is not promised. Artifacts/build scripts and downstream work retain provenance; scripts run offline confined.

Authenticated/private reads and arbitrary search remain separately reviewed exact asks. Browser/MCP/site/extension powers are not inherited. Model auth belongs only to trusted adapters. No new provider/account/tier/paid fallback automatically.

### 4. Scoped authority, stop and project pause — one shared gate

Activation outside bot-writable Git records factory/lead, projects/linked folders, action classes, approved worker hashes, source/package policy, finite card/day/run allowances, expiry/revocation generation and project destinations. Recommend 30-day initial expiry. Existing factories start off; only Onur activates/renews/widens. Git/config/session/name cannot; changing lead revokes rather than transfers. Existing never/stricter ceilings win. Daemon-issued `delegated` is not `you_confirmed`.

Lead may plan/reprioritize/create/assign scoped cards, maintain acyclic blockers, start peers/review, retry within brakes, continue runs within headroom, accept ordinary checked local work and request safe revert. No impersonation, reserved answers, permission widening, new spending/provider/account, larger bounds or removal of refusals. Reports/findings/roll calls stay restricted; workflows/routines intersect ceilings.

**Three rules, enforced by forged:**

1. **Factory/day is the aggregate boundary.** Every automatic start and all its usage debit the same factory/day ledger, including new cards, independent goals, replacements, factory-control runs, questions, reports/findings, routines/workflows, retries and wakes. There is no budget-bearing goal/root issuance or per-control budget mint. Card creation never adds daily headroom. Only a person raises the daily allowance. Actual-provider limits remain explicitly soft (§5).
2. **Card limits are loop brakes, not an anti-evasion boundary.** They persist on that card/work across restart, deletion/reopen and sessions. The lead cannot raise that card’s limit; it may create another scoped card, which still spends the same factory/day allowance. We do not promise that a fresh-title/no-import recreation is refused merely because its subject resembles earlier work. No semantic comparison, finite goal queue or lifetime goal counter is needed.
3. **Stop ends a card and what it started; project pause prevents more automatic work in that project.** Authorizations inherit daemon-recorded causal ancestry and card/work generations automatically. Card Stop closes that work generation, invalidates active/dormant descendants on other cards too, denies their tools/broker/arrival at the shared effect fence and dispatches cancellation to models/commands/checks/jobs/deliveries. Unrelated siblings or independently admitted cards do not inherit that stop. A clean lead/session cannot detach recorded ancestry. Conversely, Stop is not a prohibition on ever considering the same subject again. For that, a person pauses the project. Its durable pause gate rejects automatic run/job/check starts, resumes, wakes and run extensions until a person resumes it; no lead/event/routine/Git change can release it. Broker/integration effect gates also honor the pause. Already executing confined jobs may settle and record outcomes; pause neither rewrites those outcomes nor revives a stopped generation. This is a hold, not a new cancellation scope. Factory-control runs cannot start or move work in the paused project. No text-based promise extends pause to independently admitted work in another project.

One shared authority/ancestry/project-state gate is checked at admission, resume, wake, slot claim, broker actions and irreversible arrival. Pause, stop and day state survive restart. Stop wins over resume, extension, next day and late completion. A proved pre-stop arrival is historical and needs checked take-back, not a claim it never happened. Uncertain old processes remain confined/quarantined. Creating another card cannot restore a stopped generation or an old descendant’s arrival eligibility, but can admit independent work while the project is unpaused and daily headroom remains. This limitation is intentional.

Local ceilings remain the same before/after external reads. Scoped marked questions/starts inherit marks both ways and causal ancestry, narrowing the blanket tainted-asker ban only inside activation. Preserve provenance through cards/commits/artifacts/questions/notes/findings/reports/waits/jobs/events/continuations; fresh lead/session/review/overview cannot launder it. Typed events are causes, not authorization; external prose selects no bot/action/permission. Knowledge acceptance/general-memory restrictions stay human/scoped as today.

Later bootstrap reuses proposals/forms and up to eight fixed approved versioned worker profiles: exact permissions/skills/provider/account, no provisioning power or stale reused-id grants. Marked requests supply no arbitrary persistent instructions. New profiles/skills/routines/workflows/knowledge/authority remain proposals; new folders/deletion ask. Preserve first Mac code-read consent. First dummy may use one explicitly approved starter team; automatic assembly is later, needed for final lead-only trial.

### 5. Durable run-sized limits; honest overrun

Operator observations, not remeasured: day22–58m new tokens,128–237 runs,18–54 summed hours; card median0.9m/p956.9m/max8.6m, p954/max21 runs. Cached roughly10×; tool/card-time distributions unmeasured. Propose twice card p95 and1.5× busiest day, rounded:

| Meter | Each card/work loop brake | Whole factory UTC day / concurrent |
|---|---:|---:|
| New: uncached input including cache creation once + output | 14m | 87m/day |
| Cached-input reads, separate | 140m | 870m/day |
| New runs including continuations/descendants | 8 | 360/day |
| Peer nesting / causal depth | 3 / 6 | within totals |
| Recovery/check/acceptance retries | 3/stage; hold at 2 identical failures | within totals |
| Outstanding waits | 4 | 8/bot,64/factory |
| Background commands/checks, shared slots | 2 concurrent/card | 4 concurrent/factory |
| Tool calls | 28,000 | 174,000/day |
| Live model/job/check time, summed | 14h | 81h/day |
| Lead run extensions | ≤16/run | no aggregate increase |
| New spending | zero unless separately authorized | zero unless separately authorized |

Cached sizing provisional10×; tools provisional two/thousand new tokens, **not measured**; card14h proportional81×14/87, not measured p95. Instrument/review before activation, no unlimited measurement exemption. No hidden smaller card/day gate. Twenty-one-run outlier asks once for finite card extension, e.g.16 more starts; creating a replacement card does not extend the old card or refund daily use. Strict routine/report ceilings remain disclosed.

**Run is the unit, not an internal model turn.** No per-turn/session-internal reservation. Admission and continuation checkpoints transactionally check card/ancestor brakes, factory/day ledger, current scope/pause/stop and slots. Same-run resume counts no new start, but use/headroom/extensions persist; wait continuation counts one new start. All live token consumers, even held/tool-using sessions, count concurrency; only actually paused/closed sessions release it.

Each run checkpoint grants at most **1m new,10m cached,150 calls,15 active model minutes**, clamped to relevant remaining headroom. Lead’s deterministic activated policy extends only exhausted meters, ≤16/run, without a paid lead poll or Onur run-budget ask. At aggregate threshold admit no new run/extension; active runs consume only prior remainder then hold, never refill repeatedly. Card brakes can hold that card; daily exhaustion holds the whole factory’s automatic admission. No factory-control exemption.

With **three live model consumers**, maximum planned outstanding allowance is **+3m new/+30m cached**: card14m/140m can settle17m/170m; day87m/870m can settle90m/900m in allowance accounting. One consumer has +1m/+10m. Changed concurrency C must display C×chunk, and old trillion-token settings cannot leak into this class. Starts/tools/waits are daemon-admitted, not token-style overshoot. Summed active-time planned tail ≤3×15m+4×60m=**4h45m**, plus termination latency; checks share command slots. Command deadline default10m,max60m.

**This is not a hard actual-provider token/cost maximum.** Source counts both adapters’ usage but checks budget at drive/tool boundaries, not continuously at every usage event. Internal calls/retry/compaction/delayed/missing telemetry have no inspected pre-usage ceiling. Actual use includes an extra late/unreported term with **no established finite maximum**. Never call90m a provider-enforced cap. #310 must prove both adapters’ run-level meter/hold/watchdog/unknown-correction behavior with fake sessions before release2 and record versioned conformance before activation. Unknown use holds new starts/extensions, not zeroed at restart. A duration watchdog proves no token ceiling. Subscription activation needs independent review and explicit Onur acceptance of this weaker assurance; hard-limit classes stay off. Automatic metered accounts remain off without a separate finite provider/account cost bound covering in-flight/unknown use. Existing subscription is not new spending; new account/tier/paid fallback always asks.

Charge each effect once to factory/day and applicable card/ancestor brakes; factory-control without a card still counts day. Persist usage high-water/corrections, starts, grants/extensions and unknowns transactionally. No session/bot/card replacement/activation renewal/take-back refunds daily use. Nondecreasing UTC day/high-water; backwards clock/timezone refunds nothing. Midnight resets only daily thresholds, not card brakes, stops, pauses, deadlines or grants. Late use charges original interval; unresolved cross-day use holds admission until reconciled. Day renewal cannot authorize a paused/stopped action.

One durable chat question per card-bound generation or factory/day, coalescing overlapping holds; no model needed to create it. Only the person raises card/day bounds; ticks/children update the question, not repeat it. Lead continues subordinate run chunks, never answers these questions as Onur. Distinguish accounted use, outstanding allowance and unknown actual use in records.

### 6. Waits and background commands

Reuse SQLite writer/outbox/offsets, workflow waits, deterministic keys/routine host. Waits are database activity, not routine files or held approvals. Types: own admitted command completion; accessible scoped card Done/work generation; run finished/failed; named check exact revision/definition; wall-clock target. Mandatory condition deadline≤7days and authority expiry. Persist identity, shared scope/ancestry/project, bounded continuation context/result refs and provenance. Reject inaccessible/cross-factory targets, own unfinished Done, cycles and guessed future generations.

**Outcome is immutable:** pending→satisfied/expired/cancelled once. Deadline bounds occurrence only: authoritative persisted occurrence strictly before D satisfies; equality/after expires. Timer target<D. Registration evaluates state/outbox position and ends session transactionally; already-satisfied eligible conditions settle there. No payload timestamp backdating. Matcher delay/sleep/restart cannot turn a recorded before-D success into timeout; late completion cannot rewrite expiry.

**Delivery is separate:** awaiting admission→queued→running→delivered, or cancelled/closed. One wait/outcome continuation identity and one run admission/start claim; restart reconciles that same run, never another continuation. Provider/card/day/project-pause hold keeps outcome/result and delay reason without model polling. Passing D during hold changes nothing: before-D success delivered at14:00 after a12:00 deadline is still satisfied. No implicit dispatch deadline/refresh. Retained delivery consumes capacity. Stop cancels pending outcome or, if already settled, delivery only; active deliveries are ordinary descendants. Authority expiry/removal/deletion can cancel delivery, never rewrite outcome. Re-added ids cannot resurrect; deletion erases content with necessary non-content cancellation/deduplication identity only. Held approvals never become lead-answerable waits.

Background commands have the identical foreground boundary. Persist job/digest/authority/ancestry/project/copy/launch intent/deadline/limits/output refs before launch; forged supervises, not the model. Release model only after durable ownership/wait registration; command spends job slot. Writing jobs retain writer turn/copy/pending commit through terminal/reconciliation; read-only overlap needs enforced read-only reach. Captured output≤5MB, retained bounded/redacted excerpts; exit/cancelled/unknown, never false success. Deadline/cancellation supervise groups/descendants. Restart uses process-start/supervisor identity, not PID alone; proven live resumes, ambiguous launch/outcome never blindly reruns. Quarantine uncertain mutable domains, pin copies and use fresh executable follow-on copies. Minimum stop/restart/unknown safety precedes activation; exhaustive recovery convenience may follow.

### 7. Supervision, not another operator

Typed persisted conditions: run failed;15 active minutes no durable progress; question overdue at shorter deadline or24h; eligible Ready idle60s; run/card/day exhausted; provider limited/cleared. Intentional wait/approval/writer hold/backoff/pause is not stall. Persist episode/work identity; transition/match/coalesced lead admission/offset transactionally once. All control counts factory/day, honors inherited stop/project pause/backoff and cannot spin model polls. No capacity means factual hold only. Reuse overview/findings/reports without upgrading their tools or laundering marks.

Recurrence may propose a standing routine through existing proposal/trust path, adding only missing bot-facing adapter. Onur alone approves creation/activation/automatic-start changes; install inactive. No wait/event/output can install authority.

### 8. Destination, exact acceptance and take-back

One activation choice per project: **A**, Pixelbots-created new folder/repository receives checked work automatically; **B**, existing repo’s factory branch, person checkout/main unchanged, one exact yes promotes checked batch; **C**, explicitly chosen existing local branch receives whole-gate checked work with approved safe checkout effects. Protected/outside/dirty-conflict/changed-target work still asks; every push asks.

**Onur chose C here on2026-12-30**, per AGENTS.md: reviewed work after scripts/check.sh on exact commit; permission/remote-entry enforcement changes and pushes still ask. Do not silently revoke that or demand ordinary per-arrival yes. Reconcile actual dogfood/operator ref arrangements before activation. Integrator alone pins canonical repo/common-dir/mode/ref/checkout effects; commands cannot reach shared Git admin. Serialize canonical repository across projects/factories, hold conflicting authorities, preserve unrelated dirty files; no stash/tag/other-branch/history rewrites.

Reuse turns/arrival queue/checks/CAS/safety snapshots/durable steps. Seal immutable candidate from current destination/card tips with walled Git, then fresh independent review, explicit criteria acceptance and daemon checks in separate isolated domains. One fresh independent run may record review and acceptance for a small card, never author self-acceptance. Pin exact SHA/work/config/check/profile/base/tip/verdict, applicable regression/glossary proof, quietness and no unresolved finding/unknown writer. Changed candidate/recipe/target invalidates evidence; check-written artifacts never arrive. Missing/prose/unknown is not pass.

Protected union: factory/permissions/profiles/knowledge/skills/routines/workflows/MCP; startup/session/trust/commands/process/network/sandbox/secrets/protocol/remote-entry/pairing/approval rendering; CI/check definitions/migrations/deploy-publish; source-policy/credential/reach/authority changes and named project paths. Detect actual rename/delete/link/case/generated effects. Ordinary approved-version manifests/locks are not blanket protected. Protected exact candidate needs Onur yes, every boundary-changing PR needs his yes before main. Source-package approval is not main approval.

Immediately before movement recheck target/evidence/authority/quietness and shared ancestry/project-state gate, not just child’s own generation. A stopped parent’s cross-card child cannot arrive. CAS observed tip→exact checked candidate, no force, same stop/intent fence. Journal intent/evidence/moving/arrived; crash inspects real refs, finalizes proved movement once, rechecks unperformed movement, holds ambiguity. Done/dependent release once after verified arrival; B Done means factory branch only. No whole-goal queue/completion gate is introduced.

Before movement Stop cancels intent. After proved arrival take-back is a new revert atop current destination, never reset/force; preserve later/dirty work and require same fresh gates. B auto-revert only factory branch; promotion asks. A/C ordinary checked revert stays in unchanged scope. A new recovery intent cannot revive a stopped descendant: use a separately admitted card/work under current project state/day and its own brakes; the lead may request this within unchanged activation, but cannot resume the old stopped scope. Conflicts/protected/outside/unknown ask. No new lifetime goal recovery mechanism. Report what was/was not undone, refund nothing.

Local arrival is not PR/push/remote merge/publish/install/deploy. Disable §9.5 earned remote auto-merge for delegated descendants; separate remote authority needs explicit Onur mode choice. Human Done remains outside delegation/reserved work, no synthetic yes.

### 9. Backend contracts, not screen design

Everything waiting for the person has a durable chat question and answer path: several outstanding, independently idempotent exact question/version/scope answers; no global one-question daemon lock. One answer cannot approve another; stop/revision/revocation invalidates stale answers. Card/day extensions, protected/promotion/source/authority asks use this; subordinate run checkpoints do not.

Results remain distinct result/completion records with their own place in separate app design. Reuse overview/report/result foundations. Supply safe bounded waiting summaries from trusted state, plus pause/stop/continuation status; no raw external event/output, commands/scripts/event/run numbers/background task lists in person-facing projections. Structured diagnostics stay internal. Existing card Stop invokes §4; no wait-specific stop authority or new inspector/Activity/terminal design. Placement/navigation/rendering/screens are separate work.

### 10. Changed and preserved rules

- ADR15/38 and §§5.5,6.2,7.4–7.5,10.1,16.4: scoped attributed starts/Ready/Done; one inherited card-stop gate including active cross-card descendants, plus durable person-controlled project pause. Stop does not forbid independently admitted same-subject work; pause blocks automatic work in the project. No whole-goal stop or accepted-goal queue.
- §§7.3,16.5,16.9: factory/day allowance shared by every automatic path; card limits only loop brakes. Run continuation belongs to lead within headroom, aggregate extensions ask once. Explicit soft-provider assurance, no per-turn reservations, no automatic metered spending without separate hard cost bound.
- ADR49/§7.1: no automatic checkout fallback; sealed/fresh verification. ADR65/46/§§8.4,8.6,10.1: exact-candidate acceptance, protected asks, quietness includes jobs/deliveries; preserve existing C approval.
- ADR51/§13.1: first code-read consent/proposals retained; later fixed profiles, not arbitrary marked instructions. ADR61/§9.1: same picker/areas/blockers, scoped lead-created marked work, no second picker.
- ADR48/52/62: reuse overview/restricted findings/read-only reports; separate metered control and distinct Results. ADR67: existing scoped memories/scoring/marks/knowledge retained; only actual point16 uptake gap, later.
- ADR6/57/59: same restrictions both adapters, run-level proof outstanding, no provider-native host/web tools. ADR8/11/34/37/43: secrets/Git retained, browser/MCP/site powers not inherited; explicit source broker instead of open network/interactive exception.
- ADR16/17/31/40 and §§9.1–9.2,15.1,16.4: reuse routines/outbox/gates/workflow waits; add outcome/delivery/jobs/supervision only. Standing routines still Onur’s. ADR24/55/71: human knowledge acceptance/deletion retained; waits/jobs participate in safety/content erasure. ADR69/70: screens separately designed, daemon supplies chat question/result/safe-state contracts.
- §§8.7,9.5,16.9: explicit destination A/B/C and no inherited remote/publishing authority. Mac protection/resource limitations stated honestly.

### 11. First useful steps and later work

Design acceptance/refusal proofs/independent review/Onur protected-main yes first; #300 before #306. Shared backend edits serialized, one PR/card; split excess first.

1. **Copy commands stop asking:** #306→#307→#308→existing#6; eligible part of≈1,000 command asks/day, measure actual share. Proven offline/custom projects may qualify before simulator. No orchestration/budget redesign needed for this first reduction.
2. **Current runs continue:** #310 ledger/both-provider run-hold proof + narrow #311 activation/lead policy/shared stop-pause gate; eligible47 run-budget asks/day become lead decisions inside remaining allowance. No broad peer control or goal-queue engine.
3. **Scoped teammates start:** #309/#311/#312, approved starter team/existing picker; eligible part of57 start asks/day. Cards may be parallel; new cards add no daily allowance. No automatic arrival requirement for these first reductions.

First fake non-Swift/Rust dummy can use approved starter team, no auto-Done. Later #324→#326 waits/jobs; #313 folds #314 bounded recovery into one supervision/routine-proposal controller; #316→#317 fresh evidence then reuse arrival/revert; #315 profile bootstrap for final lead-only trial; #318 only ADR67 point16. Rich180-day records/cross-factory moves/exhaustive crash convenience later, never minimum stop/unknown/restart safety. Screens #319/#320 reconciled by lead with separate design, not memory dependency. #321/#322 consolidate independent QA/review, not replace per-PR gates. #323 separately approved real-model trial after fake rehearsal; exercise wait across restart/job/event/timeout/stop/pause/routine inactive until yes, log interventions as cards. No installed data/login item/Keychain/push/publication.

### 12. Review, tradeoffs and explicit checkpoints

Review escapes, daily-ledger omissions/reset/hidden consumers, borrowed yes, inherited stop, pause after restart and outcome/delivery. **Fresh-title recreation inside daily headroom is not a refusal requirement.** It may evade a card loop brake; this deliberately makes no semantic/lifetime-goal guarantee. Stopping one card does not stop siblings. A person pauses the project when no more automatic work there is wanted. No serial goal queue or repeated per-subcard approvals.

Other costs: new package sets still ask, source selection/timing observable; fresh copies/rechecks cost disk/time; simulators keep asking; tools/cache/time limits provisional; actual unreported provider-token maximum absent; no kernel/hostile-code availability guarantee. These are recommendations requiring review/Onur acceptance, not promises already enabled.

**Literal design acceptance — goal/operator approval/card completion is not an answer:**

> Onur: I accept revision ___ of “Pixelbots: a factory runs under its lead”, its exact spec edits and test/card plan after reviewer findings are resolved. The factory/day allowance covers every automatic start; only a person raises it. Card limits are loop brakes, not an anti-evasion boundary. Stop ends a card and its causal descendants, not independent work on the same subject; a person-controlled project pause prevents automatic work in that project until resumed. I accept run-sized admission limits, displayed outstanding allowances and the lack of a hard bound on unreported provider tokens for already authorized subscription use; automatic metered spending stays off without a separate hard cost bound. I accept the command/read/wait contracts and project destination choice, preserving my existing local-main choice here. Screens are separate; forged supports chat questions and distinct Results. This is design approval only, not activation, installation, new spending, protected-main approval, live trial, push or publication.

**Separate activation:** tested revision/provider conformance, factory/lead/projects/folders, project mode/repo/ref/checkout effects, profiles, source/package identities, finite card/day/chunk/slot limits, displayed tails/unknown policy, expiry/revocation and stop/pause state. Existing approvals recorded accurately; no Done/ADR transcription substitutes for new authority approval. Fake models/commands/clocks until separate live yes.
