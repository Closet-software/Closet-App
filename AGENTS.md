# AGENTS.md

Instructions for AI coding agents working in this Rust project. Explicit user instructions and existing project conventions take precedence over this file.

## Before you code

- Read `Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`, and CI config if present.
- Check the edition, MSRV (`rust-version`), workspace layout, and feature flags. Don't use APIs newer than the MSRV.
- Check for a task runner (`justfile`, `Makefile`, `xtask/`) and prefer its commands.
- Read the surrounding code and follow its patterns.

## Commands

```sh
cargo check --workspace --all-targets                  # fast feedback
cargo fmt --all                                        # format
cargo clippy --workspace --all-targets -- -D warnings  # lint
cargo test --workspace                                 # test, including doctests
cargo test -p <crate> <test_name>                      # focused test
cargo doc --workspace --no-deps                        # build docs
```

Also test relevant feature combinations. Don't assume `--all-features` is valid, as features may be mutually exclusive.

## Code style

- Let `rustfmt` decide formatting.
- Follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/).
- Keep visibility minimal: private, then `pub(crate)`, then `pub`.
- Prefer borrowed parameters (`&str`, `&[T]`, `&Path`) unless ownership is needed.
- Make invalid states unrepresentable with enums and newtypes.
- Match exhaustively on enums you control. Avoid `_ =>` where it would hide new variants.
- Prefer concrete code until generics or traits have a real use.
- Don't add `.clone()`, `Rc`, or `Arc<Mutex<_>>` just to satisfy the borrow checker. Reconsider ownership first.
- Scope any `#[allow]` or `#[expect]` narrowly and state the reason.

## Error handling

- Libraries: return typed errors (e.g. `thiserror`). Binaries: `anyhow` or `eyre` is fine.
- Propagate with `?` and add context at meaningful boundaries.
- No `unwrap()` on recoverable failures. Use `expect()` only for invariants, with a message explaining why it holds. Both are fine in tests.
- Never silently discard a `Result`.
- No `todo!()`, `unimplemented!()`, or `dbg!()` in finished work.

## Unsafe code

- Do not introduce `unsafe` without approval.
- Keep unsafe blocks minimal, behind a safe interface.
- Every unsafe block needs a `// SAFETY:` comment. Every public unsafe function needs a `# Safety` doc section.
- Run Miri on affected code where supported.

## Async and concurrency

- Use the runtime already in the project.
- Never block an async executor. Use `spawn_blocking` or an equivalent.
- Don't hold a sync lock guard across `.await`.
- Consider cancellation safety, especially in `select!`.
- Prefer bounded channels and define shutdown behavior for spawned tasks.

## Performance

- Correctness and clarity first. Measure in release mode before optimizing.
- Avoid needless allocations and copies in hot paths.
- Back performance claims with a benchmark or profile.

## Testing

- Add or update tests for every behavior change. A bug fix gets a regression test.
- Unit tests go in `#[cfg(test)]` modules, integration tests in `tests/`.
- Cover error paths and edge cases: empty input, boundaries, overflow, Unicode.
- Keep tests deterministic. No real network access, wall-clock dependence, or sleep-based synchronization.
- Never delete, weaken, or `#[ignore]` a failing test to get a green run.

## Documentation

- Document public items with `///`, including `# Errors`, `# Panics`, and `# Safety` where applicable.
- Comments explain why. The code should show what.
- Update the README, examples, and changelog when user-facing behavior changes.

## Dependencies

- Prefer `std` or an existing dependency. Ask before adding a new one.
- Check maintenance, license, MSRV, and transitive cost.
- Enable only the features needed.
- Use `[workspace.dependencies]` if the workspace already does.
- Don't run a broad `cargo update` or hand-edit `Cargo.lock`.

## Security

- Treat external input as untrusted. Validate at the boundary.
- Use checked or saturating arithmetic where overflow is possible, choosing based on the intended semantics.
- Avoid panicking indexing on untrusted data. Use `.get()`.
- Never log or commit secrets.
- Run `cargo audit` or `cargo deny check` if the project uses them.

## Working agreements

- Make the smallest change that fully solves the task. No unrelated refactors.
- Fix root causes, not symptoms.
- Don't edit generated code. Change the source and regenerate.
- Ask before breaking a public API, raising the MSRV, changing the edition, or modifying CI.
- Don't commit, push, or publish unless asked. Never run `cargo publish` on your own.

## Definition of done

-`cargo fmt --all -- --check` passes
-`cargo clippy --workspace --all-targets -- -D warnings` passes
-`cargo test --workspace` passes
-New behavior is tested and public items are documented
-No unrelated changes in the diff
-The summary states what changed, what was verified, and what could not be verified
