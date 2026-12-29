# R3 / card #206: isolated implementation

R3 is **not complete**. Its fake-only usable-when flow has not run. Nothing here
pairs a phone, opens a relay connection, or exposes an RPC handler. Keep #206 open;
independent security review and Onur's review are required before any main merge.
No dogfood integration, deployment, real device or personal configuration changes.

## First step: read-only gate

`forged/src/phone/calls.rs` checks requests independently of transport and storage:

- Before the hello is answered, only `session.hello` is accepted. A validated
  `Hello` must be consumed by `hello_answered` after the successful reply is
  queued; validating a hello alone never opens reads. Only a regular hello opens
  reads. Answering a pairing hello makes this session terminal: no reads or new
  hellos are accepted on it; the future server must close the pairing channel.
- Hello uses the existing `forge_proto::phone` types and version constants. A
  `session` field is forbidden even if null or other params are malformed.
  `protocol` is rejected: it belongs to the Mac's socket, not a phone. Params must
  be an object, and `request_id` is invalid on a hello, including when null. The
  session-field refusal takes precedence over other malformed fields. Bad params
  are invalid; old/new phone versions give the specified update advice and data.
- After hello, only `Access::Read` from #180's reviewed list is accepted. Every
  listed write stays forbidden in R3, even with a request ID. Unknown methods,
  tool methods, phone administration and the current-card reader stay unavailable.
- The event predicate allows only `factory.loaded` and the seven specified
  dot-delimited groups. It will be used for both replay and live events. Deltas,
  their coalescing and actual event forwarding are not implemented yet.

`Hello` proves only that the params passed these checks, **not** that a phone is
paired or authenticated. Pairing-door restrictions, pairing-secret/key checks,
and constructing a hello response belong to the later server. The module is
private and not wired to the daemon; its non-test dead-code expectation is
explicitly temporary until that wiring. No Unix socket, report or bot-tool gates
were changed. Registration in `lib.rs` is the sole existing production-file edit.

## Verification of this step

The initial synthetic unit tests ran red against an unimplemented gate (13
failed, 1 passed), then all 14 passed, including the unchanged reviewed regular
and pairing hello fixtures. Independent review found three blockers despite
those passes; the corrections below await independent re-review. For the initial
implementation, each refusal check was deliberately broken, its targeted test
observed failing (exit 101), then restored:

| Broken check | Test catching it (`phone::calls::tests::` prefix) |
|---|---|
| Skip hello-required | `every_method_but_hello_requires_an_answered_hello` |
| Ignore a bot-session field | `a_phone_cannot_name_a_bots_session_even_with_invalid_other_params` |
| Ignore Mac protocol | `a_phone_hello_has_no_mac_protocol` |
| Accept an old version | `a_version_too_old_says_to_update_the_app` |
| Accept a new version | `a_version_too_new_says_to_update_the_mac` |
| Default malformed params | `malformed_hello_params_do_not_open_the_gate` |
| Permit listed writes | `even_listed_writes_are_refused_while_the_phone_is_read_only` |
| Permit unlisted methods | `every_method_outside_the_list_is_forbidden_after_hello`, `unknown_names_and_near_misses_are_not_reads` |
| Broaden factory.loaded to factory.* | `events_outside_the_seven_groups_never_reach_a_phone` |
| Drop the event-group dot | `only_factory_loaded_and_the_seven_event_groups_are_sent` |

No denial test was weakened. `cargo fmt --all`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked` passed after restoration. Workspace tests used
an isolated `FORGE_HOME`, `FORGE_NO_LAUNCHD=1` and the fake Claude. No ignored/live
checks were requested. This is not the pre-merge `scripts/check.sh` gate or an
independent security review.

## Review corrections (run 860)

The gate remains unwired. The follow-up changes only `phone/calls.rs` and this
record; it preserves the reviewed protocol types, lists and fixtures.

1. A checked hello now distinguishes regular and pairing params internally.
   Only the regular kind can enter `Reading`; an answered pairing hello enters
   terminal `PairingAnswered`. The existing pairing fixture proves it cannot
   unlock any read or accept a later regular hello. A previously checked regular
   hello cannot reopen that terminal state either. `Hello` keeps its constructor
   private so callers cannot manufacture either checked kind.
2. Non-object hello params and any `request_id` give `INVALID_PARAMS`. Tests
   include arrays serde otherwise accepts as structs, scalar params, both hello
   fixtures, null/other request IDs, and session refusal before invalid fields.
3. Explicit event denial covers `permission.decided`, `workflow.step.started`,
   every `WorkflowStatus::ALL` name and every `AttemptStatus::ALL` step name.
   This includes `workflow.running`, `workflow.waiting_gate`, `workflow.cancelled`
   and step running/passed/failed/stopped, without removing existing deny cases.

The new regression tests first exposed four behavioral failures on the original
gate. Self-review added a red/green regression for an earlier checked hello
reopening the terminal pairing state. After correction all 22 gate tests passed.
Each mutation below was applied individually to production code, its named test
failed with exit 101, and the mutation was restored; no test was relaxed. Tests share the
`phone::calls::tests::` prefix.

| Broken check / admitted event | Test catching it |
|---|---|
| Pairing answer enters `Reading` | `an_answered_pairing_hello_never_opens_reads` |
| Bypass the terminal pairing state | `a_pairing_channel_cannot_restart_with_a_regular_hello` |
| Let an earlier checked hello override terminal pairing | `an_earlier_checked_hello_cannot_reopen_an_answered_pairing_session` |
| Skip object validation | `a_hello_requires_object_params_even_when_an_array_would_deserialize` |
| Ignore `request_id` | `a_hello_cannot_have_a_request_id_even_when_it_is_null` |
| Validate `request_id` before `session` | `a_phone_cannot_name_a_bots_session_even_with_invalid_other_params` |
| `permission.decided` | `permission_decisions_never_reach_a_phone` |
| `workflow.running` | `every_workflow_status_event_is_refused` |
| `workflow.waiting_gate` | `every_workflow_status_event_is_refused` |
| `workflow.cancelled` | `every_workflow_status_event_is_refused` |
| `workflow.step.started` | `every_workflow_step_event_is_refused` |
| `workflow.step.running` | `every_workflow_step_event_is_refused` |
| `workflow.step.passed` | `every_workflow_step_event_is_refused` |
| `workflow.step.failed` | `every_workflow_step_event_is_refused` |
| `workflow.step.stopped` | `every_workflow_step_event_is_refused` |

Passed on the final restored code:

- `cargo test -p forged --lib --locked phone::calls::tests`: 22 passed.
- `cargo test -p forge-proto --locked --test phone`: six passed; fixtures unchanged.
- `cargo fmt --all`.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- `cargo test --workspace --locked`: passed; existing ignored tests stayed ignored.
  Tests used a disposable `FORGE_HOME`, `FORGE_NO_LAUNCHD=1` and the card copy's
  `forge-fake-claude`, never the real CLI against personal data.

Self-review followed the thermo-nuclear skill: checked hello kinds remain
private, the terminal transition is explicit, the event allowlist is unchanged,
all existing refusal tests remain, and only the isolated gate and this record
changed. The gate file is slightly over 600 lines because of colocated refusal
tests; its roughly 150-line production surface remains cohesive and unwired.
This is not independent acceptance or the pre-merge `scripts/check.sh` gate.
No acceptance, live, relay or external-network testing was added in this correction.

**Before integration:** Onur still needs to add both phone paths to
`forge/forge.toml`'s `never_paths` (spec-relay §13.3). No configuration or permission
changes are authorized here. Independent reviewer acceptance is required before
any further fake-only R3 implementation; this correction is not R3 acceptance.

## Remaining R3 work and coordination

1. Private `phone.toml` persistence, isolated secret-store keys, phone numbering,
   public connection/answer keys, and corruption/permission refusal tests.
2. Pairing lifecycle: one attempt/120 seconds, your confirmation, one pairing
   hello, refusal delivery before door closure, reconnect within 30 seconds,
   eight-phone cap, and removal/revocation including while offline.
3. A daemon-owned outward link and per-phone serving tasks using the established
   `forge-phone` library. Unknown-door rejection, handshake/hello/silence deadlines,
   bounded queues, Full-channel closure, newer-connection replacement and shutdown.
4. Read dispatch through this gate and the existing RPC handlers; size and open
   request limits, subscription replay/live filtering, delta coalescing, and all
   refusal tests named by spec-relay §11.1. Authentication and pairing must precede
   any reads; pairing channels never become ordinary read sessions.
5. Mac-only pairing/status/removal RPCs and `forge phone pair|list|remove` with
   synthetic CLI fixtures; bot-session and command-line refusals stay intact.
6. The complete fake acceptance test: a throwaway forged with fake Claude and
   loopback relay prints a pairing code; fake phone pairs after `y`, reads a chat,
   and is cut off by removal. No live environment is needed or authorized.

Before integration, coordinate `daemon.rs`, further `lib.rs` startup wiring,
`rpc.rs`/its handlers and the CLI's registration/parser files with their owners.
`server.rs` must keep its existing bot-session rules; coordinate before any edit
there. #153 reports and #185's current-card tool remain independent and unexposed.
The shared progress checklist is unchanged; R3 remains unticked.
