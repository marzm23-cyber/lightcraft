# Draft upstream issue: clippy `drop_non_drop` fails `cargo xtask ci` on Rust 1.97

Draft only. Not posted anywhere.

## Problem
On Rust 1.97.0 (2026-07-07), `cargo xtask ci` stops at the `clippy` step. Clippy reports 19 errors of `drop_non_drop` ("call to `std::mem::drop` with a value that does not implement `Drop`") in the test code of `lightcraft-ui-egui`. The same `drop(draw)` lines are still on upstream `main` (checked at `afc389033`); the failing run was on the fork at base `4ae55be5e`.

All 19 are `drop(draw);`, where `draw` is a closure that holds no `Drop` value. Files and line numbers:

- `crates/ui-egui/src/panels/edit/point_color_controls_tests.rs`: 271
- `crates/ui-egui/src/panels/right/history_sdk_action_tests.rs`: 375
- `crates/ui-egui/src/widgets/date_picker/interaction_tests.rs`: 524
- `crates/ui-egui/src/widgets/icon_button_tests.rs`: 191, 212, 241, 290, 308, 391, 402, 419, 445
- `crates/ui-egui/src/widgets/tests_text_button.rs`: 219, 257, 287, 301, 309, 485, 501

## Why it matters
`cargo xtask ci` stops at clippy, so the later steps (`test`, `parity`, `wasm`) do not run in a full local run.

## Proposed fix
Do not silence the lint (AGENTS.md rule 13). The `drop(draw)` calls exist to end the closure's borrow early, so the fix is to end that borrow by scope instead: wrap the closure and its uses in a block, or let it go out of scope. Each of the 19 sites needs checking by hand that the borrow really ends where `drop` was.

## Test
No new test. The fix is test-only code, and `cargo xtask ci` clippy passing on Rust 1.97 is the check.

## Not done
Not applied in this fork, so the fork's `main` still fails clippy the same way as upstream. Applying it would touch four or more upstream test files, which the personal fork rules say to avoid unless needed.
