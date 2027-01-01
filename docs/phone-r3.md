# R3 / card #206: isolated implementation

R3 is built, and its usable-when flow has run with the fake phone alone ("The acceptance run",
below). A phone can be paired through a relay you name ("The wiring"), and then reads and follows
events ("The reads"). It writes nothing. Each section is as it was written, so those before
"The wiring" say that nothing is wired, and those before "The reads" that nothing is read.
Independent security review and Onur's review are required before any main merge.
No dogfood integration, deployment, real device or personal configuration changes.

## First step: read-only gate

`forged/src/phone/calls.rs` checks requests independently of transport and storage:

- Before the hello is answered, only `session.hello` is accepted. A validated
  `Hello` is given to `hello_answered` after the successful reply is queued;
  validating a hello alone never opens reads. Only a regular hello, on a paired
  phone's own door, opens reads. A pairing channel has one line and never reads
  ("The door a hello came in by", below).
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
  dot-delimited groups (since card #271 `project.made` and `project.changed`
  too). It will be used for both replay and live events. Deltas, their
  coalescing and actual event forwarding are not implemented yet.

`Hello` proves only that the params passed these checks, **not** that a phone is
paired or authenticated. Pairing-secret/key checks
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
| Broaden factory.loaded to factory.* | `every_other_kind_of_event_never_reaches_a_phone` |
| Drop the event-group dot | `factory_loaded_and_the_seven_event_groups_are_sent_and_no_name_near_them` |

No denial test was weakened. `cargo fmt --all`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked` passed after restoration. Workspace tests used
an isolated `FORGE_HOME`, `FORGE_NO_LAUNCHD=1` and the fake Claude. No ignored/live
checks were requested. This is not the pre-merge `scripts/check.sh` gate or an
independent security review.

## Review corrections (run 860)

The gate remains unwired. The follow-up changes only `phone/calls.rs` and this
record; it preserves the reviewed protocol types, lists and fixtures.

1. A hello with a `pair` never enters `Reading`. The existing pairing fixture
   proves it cannot unlock any read or accept a later regular hello. A previously
   checked regular hello cannot reopen a pairing channel either. `Hello` keeps
   its constructor private so callers cannot manufacture a checked one. (The
   states have since been divided by door, below.)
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

Review run 869 accepted this correction (`3964ae68`) for the unwired gate. The two
`never_paths` entries it asked for are approved and on a branch of the operator's;
they aren't added here.

## The door a hello came in by (after review 869)

`Session::new` takes the `Door`: a paired phone's own, or the pairing's. The two
share no state, so there is no step from a pairing channel to `Reading`.

- A pairing door takes only a hello with a `pair`; missing or null is `FORBIDDEN`.
- A paired phone's door refuses a hello with a `pair`, and stays closed to reads.
- A pairing channel has **one line**. It's used up by whatever comes first, also by
  one that's refused (malformed, too old, no hello at all), and while the
  confirmation waits. Commit `b41eb627`, saved when run 872 failed, still took a
  second pairing hello there; its own test showed it.
- A hello checked on another channel opens nothing on this one.

**For the server:** the door comes from the relay's `open` and the key the handshake
proved, never from the hello. After any refusal on the pairing door the server ends
the channel and its pairing, so that a later `y` does nothing (§4.5).

| Broken check | Test catching it (`phone::calls::tests::`) |
|---|---|
| The first line doesn't use the pairing up | `a_pairing_door_refuses_every_second_line_while_confirmation_is_pending` and three more |
| Only an accepted line uses it up | `a_refused_first_line_uses_up_the_pairing_door` |
| A regular hello on the pairing door | `a_pairing_door_refuses_a_missing_or_null_pair` |
| A pairing hello on a phone's door | `a_regular_door_refuses_a_pairing_hello_and_stays_closed` |
| An answered regular hello opens any session | `a_hello_checked_on_another_channel_opens_no_reads_on_a_pairing_door` |
| An answered hello of any kind opens reads | `a_pairing_hello_opens_no_reads_on_a_paired_phones_channel` |

## The paired phones: `phone/paired.rs`

`Paired` reads and writes `phone.toml` (spec-relay §5.1) in the folder it's given. The
tests give it temporary folders and keys made for the test.

- **Private.** The file is made with mode 0600. One that anybody else may read or write
  is refused, and so is a link, a pipe or a folder in its place.
- **Replaced, never written into:** a new file beside it, on the disk, then renamed. An
  error means that nothing changed, in memory or in the file. If only the folder doesn't
  reach the disk after the rename, the change holds and the log says so.
- **Numbers** come from `next`, which only grows, also when every phone is removed.
- **Eight phones.** A ninth is refused with the spec's words, and a file with nine too.
- **One key and one door for each phone.** A key or door that's there already is refused,
  and an answer key that's also a connection key, which signs without Face ID.
- **Another relay** is refused while a phone is paired (moving is R12).
- **A file that doesn't read** is an error for the phones alone, and is left as it is. A
  field it doesn't know counts too. So R11's `push` and R12's `relay_before` and `moved`
  have to be added here with those steps. The error says the line and never what
  stands there, as that could be a door.

Keys, doors and the relay's address are `forge-phone`'s checked types; there's no second
key check. For that forged depended on `forge-phone` **without** `link`, with Onur's yes;
the wiring turned `link` on.
`cargo tree -p forged -e normal,features` before and after: the only new package is
`forge-phone`; the only new feature of one from outside is `aws-lc-rs`'s `alloc`.

Each was broken alone, its test seen failing (exit 101), and restored
(`phone::paired::tests::`):

| Broken check | Test catching it |
|---|---|
| The group's access isn't looked at | `a_file_others_may_read_or_write_is_refused` |
| Not only a file is read; a link is followed | `a_link_a_pipe_or_a_folder_is_refused` |
| Nine phones, a number twice, `next = 0`, a number not given out, a key or door twice, in the file | `a_file_that_contradicts_itself_is_refused` |
| A field it doesn't know, of the file or of a phone; a time that can't be written back | `a_file_that_doesnt_read_is_refused_and_left_as_it_is` |
| A stored name isn't cleaned | `a_stored_name_todays_rules_write_differently_is_cleaned` |
| A pipe's refusal isn't told from a disk's failure | `a_link_a_pipe_or_a_folder_is_refused` |
| The parser's own words in the error | `a_refusal_says_nothing_the_file_holds` |
| A ninth phone is added | `a_ninth_phone_is_refused_until_one_is_removed` |
| A used key or door is added; answer keys aren't compared; doors aren't compared | `a_key_or_a_door_of_another_phone_is_refused` |
| Another relay is taken | `another_relay_waits_until_no_phone_is_paired` |
| The last number is given again | `the_last_number_isnt_given_again` |
| The number is the highest plus one | `a_number_is_never_given_twice` |
| Memory changes before the file | `a_change_that_cant_take_the_files_place_changes_nothing` |
| The file is written into | `a_change_replaces_the_file_and_never_writes_into_it` |
| The new file has mode 0644 | `the_file_is_private_also_in_place_of_one_that_wasnt` |

Not shown by a test: that the bytes reach the disk before the rename (a power cut).

After review 894 of `beeca521`:

- The file is opened by `platform::realpath::open_read`, as elsewhere in forged. Its own
  test shows that a pipe is refused without waiting.
- `paired = 0000-01-01T00:00:00+01:00` is in the year −1 in UTC. It was accepted, and
  writing the file again would have panicked. Now a time that can't be written back is
  refused.
- A name is only shown (decided on the card): one that today's rules would write differently
  is cleaned on reading, and the file changes with its next write. One that isn't a text
  still makes the file unusable. The cases of an empty, a long and an escaped name moved
  from the refusals to the test of the cleaning for that.

## The Mac's keys: `phone/keys.rs`

The Mac's key and the place key (spec-relay §4.1) are in `platform::secrets::Store`, whose
code is unchanged. The tests use its file store in temporary folders and keys made for the
test, never the Keychain.

- **`Keys::for_pairing`** gives the keys the paired phones know. With no phone paired it
  makes new ones, in place of any that were left (§4.7).
- **`Keys::read`** never makes one. A key that's gone, isn't a key or can't be read is an
  error, as a new one would lock every paired phone out.
- **`forget_unused`** deletes both once no phone is paired, and does nothing before.
- `PlaceKey::generate` is new in `forge-phone`, beside `MacKey::generate`.

**Of the store as it is:** a file is written in place and not synced, so a power cut during
the first pairing can lose a key of a development daemon. `read` then says so.

Each was broken alone, its test seen failing (exit 101), and restored
(`phone::keys::tests::`):

| Broken check | Test catching it |
|---|---|
| The Mac's key is kept as `phone/key` | `no_secret_of_a_bot_is_one_of_the_keys` |
| New keys while a phone is paired | `the_first_pairing_makes_keys_that_later_ones_use`, `a_key_thats_gone_isnt_made_again_while_a_phone_is_paired` and one more |
| Keys that were left are used again; they're written over and not deleted; the place key isn't random | `keys_that_were_left_are_never_used_for_a_new_first_phone` |
| A new Mac's key, or a new place key, for one that doesn't read | `what_isnt_a_key_is_refused_and_left_as_it_is` |
| A store that can't be read counts as empty | `a_store_that_cant_be_read_isnt_one_without_keys` |
| The keys are deleted while a phone is paired | `the_keys_go_with_the_last_phone_and_not_before` |
| The first key that can't be deleted keeps the second | `a_key_that_cant_be_deleted_is_said_and_doesnt_keep_the_other` |

`the_keys_are_in_no_log` has no mutation of its own: it checks what the store's redaction and
`forge-phone`'s `Debug` already do.

## The relay's pass: `phone/pass.rs`

`phone/relay-pass` in the same store. The tests use temporary file stores and made-up
passes.

- **`typed`** reads what you typed: 64 characters in lowercase hex, with space around them
  dropped. The refusal doesn't repeat it.
- **It's kept with its relay,** as `<relay> <pass>`, and `read` gives it for that one alone.
  `phone.toml` has no relay before the first phone is paired, so without the address a
  pairing that failed at one relay would have sent its pass to the next `--relay`.
- **`keep`** replaces the one that's there, **`forget`** deletes it. When the last phone is
  removed the pass stays: §4.1 has it go only when it's typed anew.
- The pass alone is redacted too, not only the value with the address.

Broken in two rounds, each check failing its own test at its own line (exit 101), and
restored (`phone::pass::tests::`):

| Broken check | Test catching it |
|---|---|
| It's given for any relay | `a_pass_is_never_given_for_another_relay` |
| Capitals are taken | `what_was_typed_is_a_pass_in_its_one_spelling` |
| A file is written over and keeps its mode | `its_file_is_private_also_in_place_of_one_that_wasnt` |
| It's kept as `phone/PASS` | `no_secret_of_a_bot_is_the_pass` |
| One that doesn't read counts as none | `what_isnt_a_pass_is_refused_and_left_as_it_is` |
| A store that can't be read counts as empty | `a_store_that_cant_be_read_isnt_one_without_a_pass` |
| Not redacted when kept; not redacted when read | `the_pass_is_in_no_log` |

## The pairing's rules: `phone/pairing.rs`

`Pairing` is the one pairing there may be (spec-relay §4.5), as a state without a socket,
clock, file or randomness. Each call is something that happened, with its time from
outside; what comes back is the answer to send and how the pairing ended. `line` runs the
gate of `phone/calls.rs` itself, so a refusal on the pairing door can't leave the pairing
open.

- **One attempt, with an id.** `start` refuses while one is open. To start again, `stop` that
  one and first do what it says: if it says that a phone didn't come back, remove that phone.
  `asks`, `yes`, `no` and `stop` name the attempt by its random `AttemptId`. With any other
  they change nothing and give `NotOpen`, "this pairing is over" (review 910: a `y` typed
  under one phone's digits paired the phone that asked next).
- **120 seconds** from the start, your answer included. Each call checks the time itself, so
  a late timer lets nothing through. It's the wall clock, as that goes on while the Mac
  sleeps; a clock set back to before a wait began ends the wait.
- **One line** from a phone. A channel that leaves before it said anything uses nothing up.
- **Your yes** calls `keep` only while that phone still waits, with the relay the pairing
  started with, so nobody supplies it a second time. The number and the door are
  in its answer; the pairing is done when the phone is back by its own door, within 30
  seconds, and otherwise says to remove it.
- **The answer first, then the door:** the pairing door stays open until its channel is
  closed, or 2 seconds, for a refusal and for a yes.
- **Eight phones, one relay:** a ninth phone, or another relay while a phone is paired, is
  refused at `start`, before there's a code, and by `Paired::add` again.
- **A removal** needs no phone and no relay: a removed phone's door is off the list, and an
  `open` by it gets `close`. Removing the last phone ends an open pairing, whose code and
  digits are made of the keys that go with it; a `y` after that does nothing (review 901).
- `stop` tells a waiting phone nothing, as its door goes at once. The spec has no words for it.

**For the wiring:** one lock around `Pairing`, `Paired` and the keys, held off the async
runtime. After removing a phone, call `Pairing::removed`, then `forget_unused`. After each
call send the relay `doors` if they changed, and drop the pairing's `Channel` once its door
is gone. `came_in` is for a phone whose handshake proved its key, not for an `open`. And:

- **The relay before its pass.** Ask `Paired::room` with the relay that was named before
  `pass::keep`. Otherwise a pairing that's refused leaves the other relay's pass in place of
  the one the paired phones need.
- **The ids.** `phone.pair.wait` is `asks`, and `phone.pair.cancel` is `no`, not `stop`: a
  phone that asks is told. `stop` is only for starting again, with the id in
  `NotStarted::Open`. That id is never given to the client that wanted to start.
- **`stop` soon after a refusal** would close the door before the refusal arrived, which
  spec-relay §11.1 forbids. Before starting again, let it finish: until its channel is
  closed or its 2 seconds are over.
- **Removing the last phone** closes the relay connection (§4.6), but only once `doors` is
  empty. A phone that asked would otherwise never get its refusal.
- **`NotBack`** is said once, and the attempt is forgotten with it. If removing that phone
  then fails, try again, or it stays paired.
- **forged restarting within the 30 seconds after a `y`** forgets the attempt and keeps the
  phone, which has no `seen` in `phone.toml`. What to do then is in spec-relay §4.5, step 7:
  save `seen` before saying that it's paired, and at the start wait 30 seconds for each phone
  without one, from when its door is open, then remove it as after `NotBack`.
- **A module of its own.** `pairing.rs` is just past the 600 lines at which the house rules want
  a look. It keeps the rules alone; the wiring goes into another module, which spec-relay §5.1
  then lists.

Broken in four rounds, each check failing its own test at its own line (exit 101), and
restored (`phone::pairing::tests::`):

| Broken check | Test catching it |
|---|---|
| A second pairing starts | `a_second_pairing_waits_until_the_first_is_stopped` |
| A ninth phone: not checked at the start; one more allowed | `a_ninth_phone_is_refused_before_a_code_is_made`, for the second also `a_ninth_phone_is_refused_until_one_is_removed` |
| Another relay isn't refused; it's refused also with no phone left | `another_relay_is_refused_before_a_code_is_made`, `another_relay_waits_until_no_phone_is_paired` |
| Any secret is right | `a_wrong_secret_ends_the_pairing` |
| An answer key that's none is left out | `any_line_but_the_right_hello_ends_the_pairing` |
| A second line is passed over | `a_line_after_the_hello_ends_the_pairing_before_your_yes` |
| Another channel comes in while one asks; while the answer is on the way | `nobody_else_comes_in_once_a_hello_was_read` |
| A line of the older channel counts | `before_a_hello_the_newer_channel_takes_the_door` |
| A phone that left still asks | `a_yes_after_the_phone_left_does_nothing` |
| A used door is open on the next connection | `a_new_connection_to_the_relay_opens_no_used_door` |
| An `open`, or a hello, after 120 seconds | `after_120_seconds_nothing_waits_for_the_timer` |
| A `y` after 120 seconds; a clock set back | `a_clock_set_back_doesnt_make_a_code_last` |
| The time never ends a code nobody used | `a_code_is_good_for_120_seconds` |
| The door closes with the refusal; it never closes | `a_refusals_door_stays_open_until_it_arrived_or_two_seconds` |
| A phone that doesn't come back stays | `a_phone_that_doesnt_come_back_in_30_seconds_is_to_be_removed` |
| `stop` doesn't name the phone that isn't back | `stopping_says_which_phone_didnt_come_back` |
| Any phone counts as the one that's back | `only_that_phone_coming_in_is_its_coming_back` |
| Any door is the pairing's | `a_phone_removed_while_its_away_isnt_let_in_again` |
| A new phone's removal isn't seen | `a_new_phone_removed_before_its_back_ends_its_pairing` |
| The last phone's removal isn't seen | `removing_the_last_phone_ends_an_open_pairing` |
| The digits are in the `Debug` output | `the_secret_the_digits_and_the_doors_are_in_no_log` |
| `yes` takes any id | `a_yes_to_the_pairing_before_pairs_nobody` |
| `no` and `asks` take any id (one check for both) | `a_no_to_the_pairing_before_refuses_nobody`, `waiting_on_the_pairing_before_shows_no_other_phone` |
| `stop` takes any id | `stopping_the_pairing_before_leaves_the_open_one` |
| An attempt isn't forgotten when its phone leaves | `the_id_of_a_pairing_that_ended_does_nothing`, `a_yes_after_the_phone_left_does_nothing` |
| The id is always the same | `every_id_is_another` and the four tests of an earlier id |

When "a phone asks" became a stage of its own, five of these were broken again in the new code:
a second line, a second channel, a line of another channel, a phone that left, and the 120
seconds. Each made its test above fail.

After review 914 the phone that asks keeps its channel's gate, so `line` has one check for the
first line and any after it, and no copy of the gate's. Broken alone, seen failing (exit 101) and
restored:

| Broken check | Test catching it |
|---|---|
| The gate of `phone/calls.rs` doesn't use the pairing up | `a_line_after_the_hello_ends_the_pairing_before_your_yes` |
| A line of any channel counts while one asks | `nobody_else_comes_in_once_a_hello_was_read` |
| `yes` keeps the phone with another relay than the pairing's | `a_phone_is_kept_with_the_relay_its_pairing_started_with` |

## The wiring: pairing from end to end

`phone.rs` is what the rest of forged calls, `state.rs` the one lock, `link.rs` the task that
owns the connection out, `serving.rs` one channel. `pixelbots phone pair` is on top, with its steps
in the client library (`forge::pairing`), so that a test takes the same ones.

All tests use a relay on this Mac, made-up keys and passes, and temporary folders. Without a
relay that's named, or known from a paired phone, forged connects nowhere.

Where the spec left something open, the stricter reading:

- **An id that isn't the open pairing's** gets "this pairing is over" and nothing more. Only a
  call that was already waiting when it ended hears why.
- **Before anything is sent:** no relay, no room, another relay and a missing pass are refused
  here. `/v1/health` is asked before the pass goes out, and the pass is kept only once the relay
  took it. The keys go again if no phone comes of it.
- **`confirm` with a yes** answers once the phone is back and `seen` is saved. If that can't be
  saved, its channel ends and it isn't paired; it may try again within its 30 seconds.
- **A phone that didn't come back** loses its door at once, also while the file can't be
  written. Removing it is tried each second, it's said once it's done, and until then no new
  pairing starts.
- **After a restart** the 30 seconds begin when the relay is told the doors, and go on if the
  connection drops. Starting a new pairing removes such a phone at once.
- **Starting again** waits until a refusal on its way has arrived, for 2 seconds at most.
- **A paired phone** has its hello answered and every other call refused, `session.ping` too.
- **`pixelbots phone pair`** drops what was typed before the question, so an early `y` says nothing
  about digits nobody had seen. An input that ends, or can't be read, is a no.

Each was broken alone, its test seen failing (exit 101), and restored
(`phone::tests::` where nothing else is said):

| Broken check | Test catching it |
|---|---|
| A bot's session may call `phone.pair.*` | scenario `a_session_token_reaches_its_own_tools_and_nothing_else` |
| A bot's command line may run `pixelbots phone` | `a_line_runs_forge_only_as_one_forge_browser_command` |
| A paired phone's reads are answered | `a_paired_phone_can_call_nothing_but_hello`, now `a_paired_phone_can_call_the_reads_of_the_list_and_nothing_else` |
| Any key is right at a phone's door | `another_key_at_a_phones_door_gets_no_answer` |
| A ninth phone is refused only after the relay was asked | `a_ninth_phone_and_another_relay_are_refused_before_anything_is_sent` |
| Another relay's pass is kept over the paired phones' | `a_pairing_that_starts_late_leaves_the_paired_phones_their_pass` |
| What's there isn't asked whether it's a relay | `what_isnt_a_relay_gets_no_pass` |
| A pass is kept before the relay took it; the keys stay when no pairing came of it | `a_pass_the_relay_refuses_is_said_and_not_kept` |
| A missing pass isn't told apart | `a_relay_without_a_pass_asks_for_one` |
| A yes before a phone asks | `a_yes_before_a_phone_asks_does_nothing` |
| A second answer after a yes | `a_phone_is_paired_once_its_digits_were_compared_and_its_back` |
| A new pairing doesn't wait for the refusal before | `starting_again_lets_the_refusal_before_arrive` |
| A phone that doesn't come back stays | `a_phone_that_doesnt_come_back_is_removed_again` |
| It keeps its door while it can't be removed; that it's gone is said too early; it isn't tried again; a new pairing starts meanwhile | `a_phone_that_cant_be_removed_is_shut_out_and_tried_again` |
| A phone whose coming can't be saved is paired | `a_phone_isnt_paired_before_its_coming_is_saved` |
| After a restart, a phone without `seen` isn't waited for | `after_a_restart_a_phone_that_stays_away_is_removed` |
| One that came back is removed after all | `after_a_restart_a_new_phone_has_30_seconds_to_come_back` |
| A new pairing leaves it there | `starting_again_after_a_restart_removes_the_phone_before` |
| The handshake has 60 seconds; a refused call puts off the hello's limit | `phone::serving::tests::a_channel_has_so_long_and_no_longer` |
| Late channels aren't closed | `a_channel_that_says_nothing_is_closed_by_either_door` |
| An answer that can't be read counts as a yes | `cmd::phone::tests::anything_but_a_yes_refuses_the_phone` in `forge` |
| More than the code goes to an output that's no terminal | `without_a_terminal_the_output_is_the_code_alone` in `forge` |

For five of these checks the test was too weak at first: it passed without the check, or never
ended. Those tests were changed until they failed.

Not shown by a test: that a camera reads the QR code as drawn. A test compares each module with
the code's.

After review 937 of `7ace3515`:

- **A phone that asks just before `phone.pair.wait` waits** was missed until its time was up.
- **The clock is read once the lock is held.** A call that waited behind your yes had a time from
  before it, which looked like a clock set back and removed the phone at once.
- **`State::came_in` does need its check for a phone that's to be removed.** It was called a second
  line here, behind a door that's gone. But `came_in` looks at the time itself, so the phone can
  become one in that same call, with its door still open at the relay.
- **The link is rung only when a look would find something else.** While a refusal was on its way
  and a new pairing waited, it looked over and over.
- **`away.rs`** has the phones that didn't come back; no rule changed with it.
- **The QR code** is drawn only where the whole page fits (designer, run 938; spec-relay §5.9).

Each was broken alone, its test seen failing (exit 101), and restored:

| Broken check | Test catching it |
|---|---|
| What came since the look counts as seen | `phone::tests::a_phone_that_asks_just_before_the_wait_isnt_missed` |
| The clock is read before the lock is held | `phone::state::tests::a_call_that_waited_for_the_lock_has_the_time_it_got_it_at` |
| `came_in` lets in a phone that's to be removed | `phone::state::tests::a_phone_thats_to_be_removed_isnt_let_in` |
| Input from before the question is kept | `a_y_typed_before_the_question_pairs_nobody` in `forge`, in a pseudo-terminal |
| Every call rings the link | `phone::tests::the_link_is_rung_only_when_something_changed` |
| Only the QR code's own rows, or not its columns, have to fit | `cmd::phone::tests::a_qr_code_is_drawn_only_where_the_whole_page_fits` in `forge` |

In the third, the phone came in once before, so its `seen` is in the file. For one that never came
in, the check can't be told apart by a test: what keeps it from being removed, a file that can't be
written, also keeps its coming from being saved, and that alone refuses it.

### Every refusal once more, after review 944 of `3d64e137`

Each refusal in `crates/forged/src/phone.rs`, `crates/forged/src/phone/` and
`crates/forge/src/cmd/phone.rs` was looked up in the tables above. The ones in the first table here
had no test that failed without them, but for two: the time in `came_in`, which the first test
noticed in passing, and another number, where `what_isnt_a_relay_gets_no_pass` has none at all. The
tests are new, but for the first, which got a second call. No rule changed. They were broken in
three rounds, several at once, each failing its own test (exit 101), and restored.

| Broken check | Test catching it (`phone::`) |
|---|---|
| `State::opened` lets in a phone that's to be removed | `state::tests::a_phone_thats_to_be_removed_isnt_let_in` |
| `came_in`, or `opened`, doesn't look at the time itself, so a late timer lets a late phone in | `state::tests::a_phone_that_comes_back_too_late_isnt_let_in` and `…_too_late_after_a_restart_isnt_let_in` |
| `asks` doesn't, and shows digits after 120 seconds | `state::tests::digits_arent_shown_once_the_time_is_up` |
| An answer outlives its connection, and could go to another phone on the next one | `state::tests::an_answer_goes_with_the_connection_it_was_for` |
| A pairing stays open though whoever started it left before its code | `state::tests::a_pairing_nobody_waits_for_isnt_open` |
| The first of two that want to start isn't told | `state::tests::of_two_that_want_to_start_the_first_is_refused` |
| A kept pass that's gone meanwhile is made up, for a pairing or for the paired phones | `state::tests::without_a_pass_nothing_connects` |
| A second hello is taken for a read | `calls::tests::a_second_hello_is_checked_as_the_first` |
| A relay's address may answer with an error; with another number; with more than a relay says | `link::tests::only_what_says_that_its_a_relay_is_one` |
| It may take as long as it wants | `link::tests::a_relay_that_says_nothing_is_given_up` |
| An `open` nobody is expected by gets no `close` | `link::tests::a_door_that_isnt_open_gets_no_channel` |
| The older channel by a door goes on beside the newer | `link::tests::a_door_has_one_channel_the_newer` |
| A channel is served after its door is closed | `link::tests::a_channel_isnt_served_once_its_door_is_closed` |
| One that speaks no TLS isn't closed | `link::tests::a_channel_that_speaks_no_tls_is_closed` |
| One that takes no answers isn't | `link::tests::a_phone_that_takes_no_answers_is_closed` |

These had a test already and stood in no table. They were broken in the same rounds:

| Broken check | Test catching it |
|---|---|
| The link goes on with a phone `came_in` refused | `phone::tests::a_phone_isnt_paired_before_its_coming_is_saved` |
| What's no request is passed over, by a phone's door | `phone::serving::tests::a_line_that_is_no_request_is_refused` |
| The same by the pairing's | `phone::pairing::tests::any_line_but_the_right_hello_ends_the_pairing`, `a_line_after_the_hello_ends_the_pairing_before_your_yes` |
| The page's rows, or its columns, aren't looked at, in the code as it is now | `cmd::phone::tests::a_qr_code_is_drawn_only_where_the_whole_page_fits` in `forge` |

These can't be left out, as there's no value to go on with; each has a test of what's said:

| Refusal | Its test |
|---|---|
| `phone.toml` that can't be used, for `phone.pair.*` | `phone::tests::a_phone_toml_that_doesnt_read_pairs_nobody` |
| No relay; an address that's none | `phone::tests::without_a_relay_nothing_starts_and_no_key_is_made` |
| A typed pass that's none | `phone::tests::a_relay_without_a_pass_asks_for_one` |
| An id that's none | `phone::tests::an_answer_names_the_open_pairing_or_does_nothing` |
| `saw`, or `remove`, of a phone that isn't paired | `phone::paired::tests::that_a_phone_came_in_is_kept_for_that_phone_alone`, `removing_forgets_that_phone_and_no_other` |
| A phone that `Paired::add` refuses after your yes | `phone::pairing::tests::a_phone_that_cant_be_kept_isnt_paired` |

**No test can fail without these,** as nothing gets to them. They stay as a second line:

- `pairing::hello` refuses a read. The gate gives a pairing channel none.
- `Served::line` does nothing for a pairing's channel. The link gives those lines to `State::line`.
- `State::begun` passes on that a pairing is open, or that there's no room. `next_start` has just
  stopped the one before and asked for room, and only the link's one task gets there. The rules
  themselves are tested in `phone::pairing::tests::`.

**And no test makes these happen:** the system has no randomness for a key, an id or a secret; TLS
can't be set up for a channel; a pairing's answer can't be put in its channel. Each ends the
pairing or the channel, or starts none.

## A task for each phone, after review 952 of `5b05b801`

What review 937 wanted before any read is served (point 6). A phone still reads nothing: `NotYet`
in `serving.rs` refuses each read in the words it had.

- **`channels.rs` has a task for each channel** and owns them all. It ends one when the relay
  closes its channel, a newer one takes its place or its phone is removed, and all of them when the
  connection is lost or forged stops. `link.rs` waits for no phone.
- **Fair turns:** the tasks' queue to the relay holds one message, and whoever has more to send
  goes to its end each time.
- **The secret store is asked beside the lock,** in `state/errands.rs`, one thing after another. A
  task alone wasn't enough: every phone's line needs that lock.
- **Moved first, without a change:** `starting.rs` out of `state.rs`, `tests/away.rs` out of
  `tests.rs`.

Where the spec left something open, the stricter reading:

- **One call at a time for each phone,** its lines in the order they came. §5.7 allows 16 open
  requests; that comes with the reads. Until then a `session.ping` waits behind a slow call too.
- **What a phone sends during its call** waits, up to 256 messages (16 MiB). One more closes it.
- **The 60 seconds of silence go on during a call,** and while an answer is being sent. That
  something came since they began is enough, as it isn't read yet. It's looked at only when the time
  is up, so such a phone can be there for up to 120 seconds after its last message. Before its hello
  was answered nothing gives a phone more time.
- **A removed phone** gets no answer and has no further line read, also if the link hasn't heard of
  the removal. What the link had taken before may still go out ("After review 1033", below).
- **Channels have numbers of forged's own** for the state, never used twice. The relay's could be
  given out again while a line of the older channel is still on its way there.
- **Keys that went while a pairing waited to start** end that start: "the last phone was removed,
  and this Mac's keys with it; start again".

Of what's left as it is:

- A Keychain call can't be broken off. The task that waits for it ends; its thread stays until the
  Keychain answers.
- Whether a pass is there may be asked just while a new one is written. Then a start can be
  refused for want of a pass, and works the next time.

Each was broken alone, its test seen failing (exit 101), and restored (`phone::`):

| Broken check | Test catching it |
|---|---|
| A channel goes on when its number is given out again (review 952) | `link::tests::a_number_given_out_again_ends_the_channel_that_had_it` |
| The state knows a channel by the relay's number | the same |
| The secret store is asked with the lock held | `tests::side_by_side::a_keychain_that_hangs_for_a_pairing_holds_up_no_phone` |
| Keys that went meanwhile are used for a pairing | `state::tests::a_pairing_isnt_opened_with_keys_that_went_meanwhile` |
| That no pairing came is said before the keys are gone | `state::tests::that_no_pairing_came_is_said_once_the_keys_are_gone`, `tests::a_pass_the_relay_refuses_is_said_and_not_kept` |
| The keys are deleted while a pairing starts with them | the first two of `state::tests::` above |
| The calls of all phones wait for each other | `channels::tests::a_slow_call_holds_up_its_own_phone_alone`, now `a_slow_call_holds_up_no_other`, `tests::side_by_side::a_keychain_that_hangs_for_one_phone_holds_up_nobody_else` |
| The queue has room for a whole answer | `channels::tests::a_long_answer_doesnt_hold_up_another_phones_short_one` |
| A phone removed during its call is answered | `channels::tests::a_phone_removed_during_its_call_gets_no_answer` |
| A removed phone's next line is read | `channels::tests::a_removed_phones_next_line_isnt_read` |
| Silence doesn't count during a call; what comes meanwhile doesn't | `channels::tests::a_phone_that_goes_silent_during_its_call_is_closed` |
| What has no room is dropped, and the channel goes on | `channels::tests::only_so_much_waits_for_a_task`, `link::tests::a_phone_that_takes_no_answers_is_closed` |
| Ending one channel, or all, doesn't wait for the task's end | `channels::tests::a_channel_thats_ended_leaves_no_task` |
| The relay's `closed` ends no task | `tests::side_by_side::a_task_ends_when_its_phone_leaves` and three more |
| A door that's closed ends no task | `link::tests::a_channel_isnt_served_once_its_door_is_closed` |
| Tasks go on when their owner is dropped | `tests::side_by_side::the_tasks_end_when_forged_stops` |
| They do, and a lost connection doesn't end them either | `tests::side_by_side::the_tasks_end_when_the_connection_is_lost_and_both_phones_come_back` |
| The relay isn't told of a task that broke off | `link::tests::a_task_that_breaks_off_ends_its_channel_alone` |

**Two things end a task twice over,** so no test fails without one of them alone. A lost connection
calls `end_all`, and drops the owner right after. A removed phone's task is ended by its door here,
and by the relay's `closed`; `tests::side_by_side::a_task_ends_when_its_phone_is_removed_and_nothing_is_answered`
shows both together.

### After review 974 of `1eb9957a`

- **Keys that couldn't be deleted** are tried again after 60 seconds, as often as it takes; the log
  says it once. What waited to be said until they're gone is said after the first try. In between,
  the link looks once a second, as for every wait by the wall clock.
- **After a restart** `phone.toml` says that there may be some: it stays when its last phone goes.
  With it and no phone in it, forged deletes the keys at its start. Without the file it asks the
  secret store nothing, as most Macs never paired a phone.
- **What can still be left,** each time because there's no `phone.toml`: the keys of a first pairing
  during which forged was stopped or killed before a first phone was kept; those of a first pairing
  that came to nothing, if deleting them failed and forged started again before a later try worked;
  and keys whose `phone.toml` you deleted yourself. No phone that forged serves knows them, and the
  next first pairing deletes them and makes new ones (spec-relay §4.6).
- **A pairing that starts** is at one step at a time (`starting.rs`), with no rule changed. That the
  keys went meanwhile was broken again in the new code, and its test above failed.

Each was broken alone, its test seen failing (exit 101), and restored (`phone::`):

| Broken check | Test catching it |
|---|---|
| A phone that's to be removed, and is still in the file, is answered | `state::tests::a_phone_thats_to_be_removed_isnt_let_in` |
| A pairing goes on though the pass typed for it can't be kept | `state::tests::a_typed_pass_that_cant_be_kept_opens_no_pairing` |
| What came while an answer was sent doesn't count, so a phone that pings is closed | `channels::tests::a_phone_is_silent_only_if_nothing_came_while_its_answer_was_sent` |
| What had come before the silence began counts too | the same, and `channels::tests::a_phone_that_goes_silent_during_its_call_is_closed` |
| What waits unread puts off the hello's 10 seconds | `channels::tests::a_hello_that_waits_unread_for_10_seconds_is_too_late` |
| A hello in one piece with a refused call is answered, though sending the refusal took longer than its 10 seconds (review 993) | the same |
| Keys that couldn't be deleted aren't tried again | `state::tests::keys_that_cant_be_deleted_are_tried_again`, `tests::keys_that_couldnt_be_deleted_go_later` |
| They're tried over and over; the link isn't told when to look | the first of them |
| After a restart nobody thinks of keys that were left; a Mac that never paired asks for some | `state::tests::a_forged_that_starts_again_deletes_the_keys_that_were_left` |

## The reads

A phone whose hello was answered reads what `forge_proto::phone::READS` has, through the handlers
the Mac's clients use, and follows the events of spec-relay §5.6. A write is refused like a method
that isn't on the list. The gate is still `calls.rs`, asked in `Served::line` alone.

- **`reads.rs`** calls the handlers, once the gate let a call through.
- **`owed.rs`** has the open requests and the lines that wait, and their limits. It gives out a line
  only when the one before is gone, so `channels/task.rs` asks whether the phone is still paired
  just before each answer and each event.
- **`follows.rs`** has the subscriptions, one for each factory.
- **`pieces.rs`** joins what a run writes to at most four lines a second.
- **`channels/task.rs`** is the task of a channel, moved out of `channels.rs` first.

**In `server.rs`** a subscription's beginning can be called by who isn't on the socket
(`Subscription::begin`), and in `rpc.rs` `event_record` is visible in the crate: a commit of their
own, without a new rule.

**A phone that reads slowly** loses no event. The next is taken only when nothing waits to be sent,
and the rest stay in the log; each subscription has up to about 1 MiB of them read ahead, and one
event more, however long. Past 1 MiB of text that waits, what bots write meanwhile is skipped,
as on the Mac's socket; the stored message has it whole. With 16 requests open its lines aren't
read. More than 16 MiB of answers waiting, or 256 messages unread, close its channel, and it comes
back with `since_seq`. forged sees how fast the relay takes what it sends, and not how fast the
phone does.

Where the spec left something open, the stricter reading:

- **A request is open until its answer is with the link,** also one that's refused. With 16 open
  not even a line the gate would refuse is read.
- **Before its hello was answered** a phone is read one line at a time, once all it was told is
  gone.
- **Only the phone's own lines count against its 60 seconds,** not what it's sent. That lines wait
  behind 16 open requests is seen, but for those that waited already when its silence began.
- **A second subscription to a factory** takes the first one's place, so no event comes twice.
- **An answer that's too long** is `TOO_LONG` (`INVALID_PARAMS` until card #271), and never more than
  6 MiB of it are written.
- **An event over 6 MiB** closes the channel, as any line over it does (§5.7). Coming back, the phone
  meets it again. Nothing in the log is held to that size, so this rests on events being short; the
  longest kind known here holds one message's text. forged's log names the factory, the event's
  number and its kind. **Still to be decided:** what a phone gets in place of such an event.
- **A log that can't be read** closes the channel, as the phone couldn't tell what's missing.
- **What a run writes may come after its stored message,** as on the Mac; a client drops it.
- **`Caller`** (§5.4, step 5) comes with the writes: no read asks who calls.

A line that began to go out before its phone was removed may still go out in part, until the task
sees the removal: then the rest of it isn't sent, and nothing that waits behind it is.

Each was broken, a few at a time, its test seen failing (exit 101), and restored (`phone::`):

| Broken check | Test catching it |
|---|---|
| A write on the list is let through | `calls::tests::even_listed_writes_are_refused_while_the_phone_is_read_only`, `tests::a_paired_phone_can_call_the_reads_of_the_list_and_nothing_else`, and the scenario `phone_reads::a_phone_reads_what_the_mac_does_and_changes_nothing` |
| A 17th request is read | `channels::tests::with_16_requests_open_no_other_line_is_read` |
| An answer that waits doesn't count as an open request | `channels::tests::a_request_whose_answer_isnt_sent_is_open`, `owed::tests::a_request_is_open_until_its_answer_is_gone` |
| An answer over 6 MiB is sent | `owed::tests::an_answer_over_6_mib_is_refused_in_its_place`, `channels::tests::an_answer_too_long_for_a_phone_is_an_error` |
| More than 16 MiB wait | `owed::tests::no_more_than_16_mib_wait`, `channels::tests::a_phone_that_leaves_16_mib_waiting_is_closed` |
| Whether it's paired isn't asked before a line goes out | `channels::tests::a_phone_removed_during_its_call_gets_no_answer`, `an_answer_that_waits_isnt_sent_to_a_removed_phone`, `an_event_isnt_sent_to_a_removed_phone` |
| It isn't asked before a line is read | `channels::tests::a_removed_phones_next_line_isnt_read` |
| A kind outside the groups is sent | `follows::tests::whats_missed_and_what_comes_is_whole_and_only_of_its_groups` |
| An event is read from the log twice | `channels::tests::a_phone_that_reads_slowly_gets_every_event_and_its_answers_first` and one more |
| Events are taken while others wait to be sent | the same |
| What the replaced subscription had ready is sent | `follows::tests::a_factory_is_followed_once_the_newer_time` |
| More is read ahead, in bytes or in events | `follows::tests::only_so_much_is_read_ahead` |
| A log that can't be read ends the subscription in silence | `follows::tests::a_log_that_cant_be_read_is_said` |
| What bots write comes unasked | `follows::tests::what_bots_write_comes_only_if_its_asked_for` |
| Five lines a second for a run | `pieces::tests::a_run_has_four_lines_a_second_and_no_word_is_lost`, `follows::tests::what_a_run_writes_comes_four_times_a_second` |
| After a wait, those it missed come at once | the second of them |
| More than 1 MiB of it waits | `pieces::tests::only_so_much_waits` |
| Lines that come while 16 requests are open don't count, or those from before the silence do | `channels::tests::a_phone_whose_lines_wait_is_silent_only_if_nothing_comes` |
| More than one line is read before the hello was answered | `channels::tests::a_hello_that_waits_unread_for_10_seconds_is_too_late` |

Two tests were too weak at first and passed without their check: that a removed phone's line isn't
read, and that events wait their turn. They were changed until they failed.

`Served::is_late_to_begin` is a second line now, behind the deadline the task waits for.

Of §11.1, "forged, the list": `phone.push` isn't a method yet, so for now it's refused as a name
nobody knows, and `phone.push` on the Mac's socket has no test.

## Listing and removing

`pixelbots phone list` and `pixelbots phone remove <number>`, with `phone.status` and `phone.remove` behind
them (spec-relay §4.6, §5.9). Neither is on a phone's list, and a bot's session is refused both by
the rule `server.rs` had already.

- **`state/removal.rs`** shuts a phone out first and writes the file then, so a file that can't be
  written keeps nobody in. A phone that didn't come back goes the same way.
- **`state/status.rs`** makes the answer. **`standing.rs`** keeps what the link found out for it,
  and **`here.rs`** which phones are connected.

Where the spec left something open:

- **A removal the file doesn't take** is an error that says the phone is shut out. A forged that
  restarts before it worked would let the phone in again, as only that file says who's paired.
- **A shut-out phone isn't in the list of phones,** only in what's still to do.
- **What the relay hasn't heard** is known for doors this forged told it. It has heard only once it
  answered a ping sent after the new `doors` ("After review 1013", below). It's said while there's
  no connection: with one, the relay is being told.
- **Another Mac** is remembered with its time also once this one is connected again, as the two
  throw each other out in turn. It's forgotten when the last phone goes, and by a restart.
- **`phone.remove` waits up to 10 seconds** for the keys to go with the last phone, as a Keychain may
  ask you first. After that they're said to be left.
- **It also works while forged drains.**

"a phone that's to go can't be removed yet; try again" is what a new pairing says now while a phone
can't be taken out of the file; it named only the phone that didn't come back.

Each was broken, a few at a time, its test seen failing (exit 101), and restored (`phone::`, where
nothing else is said):

| Broken check | Test catching it |
|---|---|
| The rest of a long answer goes to a removed phone (review 1005, point 1) | `channels::tests::a_removed_phone_gets_no_more_of_a_long_answer` |
| An event that's too long isn't logged (point 2) | `follows::tests::the_log_names_an_event_thats_too_long_for_a_phone` |
| The removed phone isn't shut out | `state::removal::tests::a_removed_phone_is_refused_everything_at_once` and 13 more |
| That it's still in the file isn't said | `state::removal::tests::a_phone_that_stays_in_the_file_is_refused_and_said_to_be_there` |
| A shut-out phone is listed as paired | `state::status::tests::what_a_removal_has_left_to_do_is_said_until_its_done` |
| The relay is said not to have heard, though it's being told; or for ever | `standing::tests::a_removed_phone_is_untold_until_the_relay_hears_of_it` (stricter since: told isn't heard) |
| Keys that are left aren't said | `tests::removed::keys_that_cant_be_deleted_are_said_until_they_are` and two more |
| The removal doesn't wait for the keys | `tests::removed::with_the_last_phone_go_the_keys_and_the_connection` |
| It waits for ever | `tests::removed::a_removal_doesnt_wait_for_the_keys_for_ever` |
| Another Mac isn't noticed | `tests::removed::another_mac_at_this_macs_place_is_said`, `standing::tests::another_mac_is_remembered_until_this_one_leaves_its_place` |
| It's remembered after the last phone went | the second of them |
| A Mac without a phone is said to be connecting | `state::status::tests::how_the_connection_is_counts_only_while_a_phone_is_paired` |
| A phone is gone though its newer channel is open | `here::tests::a_phone_is_here_until_its_last_channel_ends` |
| Both methods are on a phone's list | the scenario `phone_removing::a_phone_can_neither_list_the_phones_nor_remove_one` |
| `phone.status` is let through on a bot's session | the scenario `sessions::a_session_token_reaches_its_own_tools_and_nothing_else` |
| A name isn't cleaned | in `forge`, `cmd::phone::paired::tests::a_name_and_a_reason_are_printed_without_escapes` |
| The list leaves out another Mac | there, `another_mac_at_this_macs_place_is_said_with_what_to_do` |
| The removal leaves out what's left | there, `whats_left_of_a_removal_is_said_by_the_list_and_by_the_removal` |

`cargo test -p pixelbots --bin pixelbots --locked phone::paired::tests::the_list_as_printed -- --nocapture`
prints the list.

## After review 1013 of `e5606532`

- **The relay has heard of a removal** once the pong came of a ping sent after `doors`. A message
  the socket took may never arrive, so `told` followed by `lost` leaves the phone unheard.
- **`phone.remove` waits for the keys,** up to its 10 seconds, also while a phone that asks, or a
  pairing that starts, holds up deleting them.
- **`Task::run`** sends `Close` in one place.
- **Designer's words** are in the list, the removal and the refusals. The test
  `the_list_as_printed` prints the states.

Each was broken alone, its test seen failing (exit 101), and restored (`phone::`, where nothing else
is said):

| Broken check | Test catching it |
|---|---|
| Told counts as heard | `link::tests::the_relay_has_heard_of_a_removal_once_a_later_ping_got_its_pong` and two more |
| A pong counts for messages sent after its ping | in `forge-phone`, `a_control_message_is_heard_once_a_later_ping_got_its_pong` |
| The link doesn't look which message was heard | the first of them |
| Whatever is heard clears every removed phone | `standing::tests::a_removed_phone_is_untold_while_the_relay_heard_only_of_its_door` |
| The removal's answer isn't held back | `state::removal::tests::a_phone_that_asks_holds_up_the_answer_with_the_keys`, `a_pairing_that_starts_holds_up_the_answer_with_the_keys` |
| Keys aren't said to be left while a pairing that lost them hangs | the second of them |

The new words weren't broken on purpose.

## Sleep, and a forged that stops

- **`awake.rs`** compares the timers with the clock forged was given, every 5 seconds. If the clock
  is more than 10 seconds ahead, the Mac slept: the connection is dropped without a goodbye and made
  again at once. What has to be waited in any case (30 seconds after another Mac took the place, 60
  after "slow down") stays, less the time slept. A clock set forward looks the same.
- **On `daemon.restart { drain }`** phones can read until the runs are done or their time is up. Then
  each channel sends the line it had begun and `close_notify`, and the socket is closed. To the app
  that's `Closed`, where a cut connection is another error. A removed phone gets nothing more, also if
  it's removed in those last seconds: the link heeds that before it takes the next piece. The phones
  have 2 seconds, the whole 5.
- **In shared files:** `daemon.rs` got one call in `drain`. `server.rs`, `sessions.rs` and
  `bridge.rs` are as they were.
- Tests that move the clock on by hand now run with a Mac that never seems to sleep
  (`AWAKE` in `phone/tests.rs`), as they aren't about sleep.
- `forge_testkit::held_relay` is a relay that reads only when a test asks it to.

Broken and restored as above; three of the drain's checks were broken in one go, each with a test of
its own that failed:

| Broken check | Test catching it |
|---|---|
| A late timer isn't noticed in a connection | `link::tests::a_timer_that_comes_late_by_the_clock_ends_the_connection`, `tests::slept::a_mac_that_slept_connects_again_and_its_phones_come_back` |
| Nor while it waits to connect | `tests::slept::a_mac_that_slept_while_it_waited_connects_at_once` |
| A connection's own sleep counts again after it | `tests::slept::sleep_before_another_mac_came_doesnt_shorten_the_wait_after_it` |
| Sleep ends every wait | `link::tests::after_sleep_it_connects_at_once_unless_it_has_to_wait` |
| The channel ends without `close_notify` | `tests::leaving::a_forged_that_stops_ends_its_phones_connections_as_tls_does`, `channels::tests::once_forged_stops_a_phone_gets_the_rest_and_a_clean_end` |
| The link doesn't wait for the channels' ends; `drain` doesn't leave the phones | the first of them |
| A removed phone is still sent the rest as forged stops | `channels::tests::once_forged_stops_a_removed_phone_still_gets_nothing_more` |
| One removed during the goodbye is still sent the rest | `link::tests::a_phone_removed_while_forged_says_goodbye_gets_no_more_of_its_answer` |
| A relay that stops reading is waited for longer than 2 seconds | `link::tests::phones_are_left_after_2_seconds_if_the_relay_stops_reading` |
| A relay that says nothing is waited for | `tests::leaving::a_forged_that_stops_doesnt_wait_for_a_relay_that_says_nothing` |
| forged waits for its phones for ever | `tests::leaving::a_forged_that_stops_doesnt_wait_for_its_phones_for_ever` |

## After review 1033 of `6af30ff2`

- **The link to the relay takes one message ahead** (`QUEUE` in `forge-phone/src/link.rs`), where it
  took 32. An answer of 5.9 MB through the relay on this Mac took 9.1 ms with either, the middle of
  30 in a release build, and another phone's short calls beside it were as quick. The relay on the
  Internet wasn't tried.
- **What a removed phone may still get,** at most, once the link sees the removal: the message it's
  sending, the one that waits behind it, and what the WebSocket library has not written yet. It
  begins to write past 128 KiB, so that's 128 KiB and one message more: 320 KiB together, where it
  was 2.3 MiB. Beside it is what the system keeps for a connection that's slow, which Pixelbots doesn't
  set. One more piece may wait in the tasks' queue; it goes out after the new `doors`, so the relay
  has nobody to give it to.
- **Whoever sends two messages without asking the link for what comes next** waits for ever now.
  `forged` always does both at once. `forge_testkit::fake_mac` didn't, and does.

`a_macs_link_takes_one_message_ahead` in `forge-phone` fails with a queue of two.

## Handshakes that fail by a phone's door

Onur decided on 2026-12-30 that a phone's door stays open, however often a handshake fails by it.
Closing it for 10 minutes, as the spec had it, was never built. `tries.rs` counts instead, and from
10 in 24 hours `phone.status` and `pixelbots phone list` say so (spec-relay §5.7, §5.9).

- **Who counts:** a channel's task, if it ends by itself, and `channels.rs`, if the link ends it.
  `State::handshake_failed` counts each, and logs it if `tries::is_logged`.
- **A day is this hour and the 23 before it,** so between 23 and 24 hours. An hour that's still to
  come, after the clock was set back, doesn't count.
- **Memory:** one number for each hour, so 24 for a phone and 192 for 8 phones, however many fail.
  A removed phone's go with it.
- **The log** gets a line for each of the first 10 by one phone's door in an hour, and then only
  when their number has doubled: at 20, 40, 80 and on, with the number in the line. The count ends
  at 4 billion, so that's at most 38 lines an hour for a phone and 304 for 8 phones, whatever the
  relay does. Nothing else would limit it within the hour: forged looks only once an hour
  whether the log is over 10 MiB, and the relay's 600 a minute leaves out whoever connects and
  leaves (see below). Too much sent before the key is proven gets no second line.
- **These are counted though nobody tried anything:** a phone that leaves before the Mac has read
  the last bytes of its handshake, and one whose handshake takes 10 seconds because the Mac's own
  connection died and nobody knew yet.

**Past 600 a minute that forged ends itself, every phone is out for a minute.** Those are a wrong
key, broken TLS, 10 seconds passed and too much sent. forged sends a `close` for each, which counts
at the relay as the Mac's, so the relay cuts the Mac off (4429) and forged waits a minute. If the
other end leaves or is replaced, the relay ends the channel itself: forged sends no `close`, and
those never count towards the 600. It takes more than 20 addresses, as one gets 30 connections a
minute. Tried here with 620 failures in a row, and the paired phone was told that the Mac isn't
there. That was so before this step, and isn't changed: it needs a decision about the relay's
limit.

Each was broken, a few at a time, its test seen failing (exit 101), and restored (`phone::`, where
nothing else is said):

| Broken check | Test catching it |
|---|---|
| The door closes after 10 failures | `tests::failing::a_phone_gets_in_after_hundreds_of_failures_by_its_own_door` |
| 9 are enough; it takes 11 | `tries::tests::nine_arent_said_and_ten_are`, `state::status::tests::ten_failed_handshakes_are_said_also_once_the_phone_came_in` |
| A phone that comes in clears them | the second of them |
| An hour counts for 25 | `tries::tests::an_hour_falls_out_after_a_day`, `a_flood_keeps_one_number_for_each_hour` |
| A removed phone's are kept; one that's shut out and still in the file is said | `state::status::tests::a_removed_phones_failed_handshakes_are_forgotten` |
| None is logged; each is; only the first 10 are | `state::status::tests::a_flood_of_failed_handshakes_is_a_few_lines_in_each_hour` |
| Too much sent is warned about before the key is proven too; never | `link::tests::failed::sending_too_much_has_a_warning_of_its_own_only_once_the_key_is_proven` |
| Another key and broken TLS don't count; 10 seconds don't | `link::tests::failed::a_handshake_that_fails_or_takes_too_long_counts` |
| Whoever left, was replaced or sent too much doesn't | `link::tests::failed::whoever_leaves_or_is_replaced_before_it_proved_a_key_counts`, `tests::failing::a_connection_that_breaks_off_before_tls_is_counted` |
| One that proved its key counts | `link::tests::failed::a_phone_that_proved_its_key_never_counts` |
| The Mac's own connection that's gone, or forged stopping, counts | `link::tests::failed::what_the_mac_ends_itself_doesnt_count` |
| A phone that's being removed counts | `link::tests::failed::a_removed_phone_doesnt_count` |
| The list says it after what a removal left | in `forge`, `cmd::phone::paired::tests::phones_that_fail_to_connect_are_said_with_what_to_do` |

`link::tests::failed::the_pairing_door_doesnt_count` was broken by nothing: a pairing's channel has
no phone's number to count by.

## What the app is told of a refusal, and of projects (card #271)

- **`TOO_LONG` (10)** is a code of its own for an answer over 6 MiB, with the sentence it had. 9 stays
  free for `TOO_MANY`.
- **`data.why`** says why a phone wasn't paired: `bad_code`, `refused` or `not_confirmed`
  (spec-relay §4.5). `pairing::not_paired` is the one place that makes them, each with its sentence,
  so neither says more than the other: a right secret that comes too late is `bad_code`, and a
  pairing that ended because the Mac's keys went is `refused`. Every other refusal at the pairing
  door has no `data`, but for the versions.
- **`project.made` and `project.changed`** are sent to a phone, by their whole names. Until then the
  gate's tests had both among the refused kinds. They moved to a test of their own, with the names
  near them; every other kind of `project.` is still refused, and three from old logs were added.
- **Handshakes that fail at the pairing door** are logged under a phone's limit, with a count of
  their own that no pairing starts anew. They're not in `pixelbots phone list`. One that a door's
  closing ends doesn't count: that's the Mac's doing, for a phone too, where the state passed it over
  already.
- **`PHONE_VERSION` stays 1.** The sentences are as they were, so an app that knows neither the code
  nor `data` still has something to show.

Each was broken, a few at a time, its test seen failing (exit 101), and restored (`phone::`, where
nothing else is said):

| Broken check | Test catching it |
|---|---|
| An answer that's too long is `INVALID_PARAMS` | `owed::tests::an_answer_over_6_mib_is_refused_in_its_place`, `channels::tests::an_answer_too_long_for_a_phone_is_an_error` |
| The refusals have no `data` | `pairing::tests::a_wrong_secret_ends_the_pairing`, `a_no_is_told_to_the_phone_before_its_door_closes`, `a_code_is_good_for_120_seconds`, `removing_the_last_phone_ends_an_open_pairing` |
| That a right secret came too late is told | `pairing::tests::after_120_seconds_nothing_waits_for_the_timer` |
| Whoever sends no right hello is told how the pairing stands | `pairing::tests::any_line_but_the_right_hello_ends_the_pairing`, `a_line_after_the_hello_ends_the_pairing_before_your_yes` |
| Every kind of `project.` is sent | `calls::tests::of_projects_only_that_one_is_made_or_changed_is_sent`, `every_other_kind_of_event_never_reaches_a_phone`, `follows::tests::whats_missed_and_what_comes_is_whole_and_only_of_its_groups` |
| `project.made` has a field that `project.list` hasn't | the scenario `phone_reads::a_phone_is_told_that_a_project_is_made_or_changed_and_no_more_than_it_may_read` |
| Each failure at the pairing door is logged | `state::status::tests::a_flood_at_the_pairing_door_is_a_few_lines_in_each_hour_and_counts_for_no_phone` |
| One whose task ends by itself isn't | `link::tests::failed::a_handshake_that_fails_at_the_pairing_door_is_told_the_state` |
| One that proved its key counts; one that ended with the pairing does | `link::tests::failed::what_ends_otherwise_at_the_pairing_door_is_no_failed_handshake` |

## A stranger at the open pairing can't fill the log (card #278)

Any key counts as proven at the pairing door, so whoever proved one and then broke the channel had a
line each time. `channels::Fault` now says which ends the state is told of: a handshake that failed by
a phone's door, one by the pairing door, and a channel that broke there once a key was proven (broken
TLS, 10 seconds without a hello, too much sent). The last has a count of its own under the same
limit, and its line is `a pairing's channel was closed`, with `this_hour`. What a phone that proved
its key logs is as it was.

A channel's task leaves its verdict where the link can read it before it says its last words, which
may wait for the queue. So whoever breaks a channel and hangs up at once is counted too, whatever ends
the task meanwhile, and once.

The first is the code from before the card. The others were broken, the last two after the review.
Each had its test seen failing (exit 101), and was restored (`phone::`):

| Broken check | Test catching it |
|---|---|
| A proven key at the pairing door has a line each time, as before the card | `link::tests::failed::what_breaks_at_the_pairing_door_once_a_key_is_proven_is_told_the_state` |
| Each of them is logged by the state | `state::status::tests::a_flood_at_the_pairing_door_with_a_proven_key_is_a_few_lines_in_each_hour_too` |
| One that closed its channel and then sent too much has a line | `link::tests::failed::sending_too_much_behind_the_channels_end_has_no_line_at_the_pairing_door` |
| One that closed its channel counts | `link::tests::failed::what_ends_otherwise_there_once_a_key_is_proven_isnt_counted` |
| A paired phone's is told the state in place of its line | `link::tests::failed::what_a_paired_phone_breaks_has_its_own_line_and_no_count` |
| What broke is known only once the last words are gone, or is lost with the connection | `link::tests::failed::what_broke_counts_once_however_the_channel_ends_before_its_last_words` |
| One that closed its channel counts for what came behind, before its last words are gone | `link::tests::failed::one_that_closed_its_channel_isnt_counted_for_what_came_before_its_last_words` |

## The acceptance run

`crates/forged/tests/phone_accepted.rs` does R3's "usable when" (spec-relay §12) with the real
programs: `forged` with the fake `claude`, `forge`, `forge-fake-phone` and the relay of
`forge_testkit`, in a temporary folder that is their `HOME` too.

1. A bot answers a post, and `pixelbots phone pair` prints a code.
2. `forge-fake-phone pair <code>` shows the digits the Mac asks about, and is paired after `y`.
3. `forge-fake-phone call channel.history` prints what the Mac reads, and its post is refused.
4. `pixelbots phone remove 1` cuts off a phone that's following the events, a later call isn't let in,
   and the keys are gone.

It found one difference: the Mac asked about `178694` where the phone showed `178 694`. `forge`
groups the digits now, as the spec has them; the made-up forged in its tests had sent them grouped.

With a removal that removes nobody, it fails at step 4. `forge` and `forge-fake-phone` are other
crates' programs, so `cargo test -p forged` alone uses those that were built before:
`cargo build --workspace --bins` first, or `cargo test --workspace`.

## Remaining R3 work

None that's known, but for the reviews. `phone.set` comes with the answers (R9). Nobody has scanned
the QR code with a camera, and nothing ran through the relay on Cloudflare: that's R4.

`state.rs` has 676 lines, `pairing.rs` 632 and `calls.rs` 768, past the 600 at which the house rules
want a look; `phone/tests.rs` has about 900 and `channels/tests.rs` 634.

`server.rs` keeps its bot-session rules; coordinate before any edit there.
#153 reports and #185's current-card tool remain independent and unexposed to a phone.
The shared progress checklist is unchanged; R3 remains unticked.
