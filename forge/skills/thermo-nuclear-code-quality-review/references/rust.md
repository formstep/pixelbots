# Thermo-nuclear review: Rust specifics

The review's rules are language-neutral. In Pixelbots' Rust code, read them like this:

| The rule talks about | In Rust, look for |
|---|---|
| `any`, `unknown`, casts | `serde_json::Value` passed around past the wire boundary, `as` casts between integer types, `Box<dyn Any>`, stringly-typed states or ids |
| unnecessary optionality | `Option<T>` fields that are always set after construction, `Option<bool>`, `unwrap_or_default()` hiding a missing invariant |
| one-off booleans and modes | `fn run(.., dry: bool, fast: bool)`; replace with an enum or separate functions |
| thin wrappers | newtypes without an invariant, traits with one implementation and no test double, `fn foo(x) { bar(x) }` |
| giant files | a `.rs` file crossing 1000 lines; `impl` blocks spanning several concepts |
| wrong layer | domain rules in `forged` that belong in `forge-core`; SQL outside `forge-store`; protocol types leaking into core |
| non-atomic updates | two `store.write` calls where one transaction should hold both changes and their events |
| sequential orchestration | awaiting independent futures one by one where `tokio::join!` is simpler |
| spaghetti growth | new `match` arms or `if let` special cases inside the run loop or the RPC dispatcher instead of their own function or module |

Also block on, in Rust:

- `unwrap()` outside tests, and `expect` messages that don't name the invariant.
- A `std::sync` lock held across `.await`.
- A spawned task nobody owns (no handle kept, no cancellation token).
- `#[allow(...)]` instead of `#[expect(..., reason = "...")]`.
- Any loosening of a deny case in the code that limits bots (permissions, command parser,
  platform, trust, secrets, protocol).

House rules: [forge-rust-style](../../forge-rust-style/SKILL.md).
