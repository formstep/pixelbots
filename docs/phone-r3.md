# R3 / card #206: isolated implementation

R3 is **not complete**. Its fake-only usable-when flow has not run. Nothing here
pairs a phone, opens a relay connection, or exposes an RPC handler. Keep #206 open;
independent security review and Onur's review are required before any main merge.
No dogfood integration, deployment, real device or personal configuration changes.

## First step: read-only gate

`forged/src/phone/calls.rs` checks requests independently of transport and storage:

- Before the hello is answered, only `session.hello` is accepted. A validated
  `Hello` must be consumed by `hello_answered` after the successful reply is
  queued; validating a hello alone never opens reads.
- Hello uses the existing `forge_proto::phone` types and version constants. A
  `session` field is forbidden even if null or other params are malformed.
  `protocol` is rejected: it belongs to the Mac's socket, not a phone. Bad params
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

The synthetic unit tests first ran red against an unimplemented gate (13 failed,
1 passed). All 14 pass with the gate, including the unchanged reviewed regular
and pairing hello fixtures. Each new refusal check was deliberately broken,
its targeted test observed failing (exit 101), then restored:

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
