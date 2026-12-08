# Windows accessibility test correction — 2026-12-08

## Finding and evidence

Baseline feature HEAD `30717bec33e14a2aa1b93bb11454fa522ac54d21`, Windows CI run [47958745606](https://github.com/ngohuunam/zrust-notify-cpui/actions/runs/47958745606), job `147115329237`: library 60 passed, binary 18 passed and four failed. Bodies and verbatim errors were incorrectly searched through AccessKit `label()`.

Pinned CPUI `d16c826fe74e2052f20b3fea3c40a815176b21b3`, `crates/cpui/src/ui/text.rs:485–508`, constructs ordinary `ui.text` as `Role::Label` and assigns the original complete string to `access.value`. Only headings use `access.label` there. `crates/cpui/src/access.rs:244–253` transfers those properties separately to AccessKit. Its own `tests/integration/access.rs:135–138` checks static text via `value()`. Buttons have control labels and must still be checked through `label()`.

App paths `src/app.rs:844` (popup body), `630–636` (main error), and `930–932` (popup error) render the body/error with `ui.text`; toast snapshots retain the underlying Card and do not replace its text. The failure is a test property mismatch, not evidence of absent app rendering, offscreen suppression or missing Vietnamese fonts. ASCII bodies failed identically. This does not independently certify real desktop glyph appearance.

## Correction and invariants

Only test code changes: helper `assert_static_text` requires BOTH `Role::Label` and exact full `value()` equality. Four existing tests use it for bodies/errors. All control labels, reply restriction matrices, reaction controls, retry labels, draft assertions and test fixtures remain intact. The error fixture includes a newline and two trailing spaces; no trim, substring matching, alternative fallback, skipping or environment conditional is introduced. App runtime code is unchanged.

Original existing files were backed up before edits as `src/app/tests.rs.bak-20261208-cifix` and `CHANGELOG.md.bak-20261208-cifix`. This document is newly created. No workflow/config/manifest/dependency/version/schema changes.

## Verification record

Before CI round 1: `cargo test --offline` passed (library 60/0; Linux binary has zero Windows-gated tests). `cargo check --offline --target x86_64-pc-windows-gnu --tests` passed. Toolchain homes: `/home/hatch/workspace/tools/rustup` and `/home/hatch/workspace/tools/cargo`. `rustfmt --edition 2021 src/app/tests.rs` completed.

CI round 1 is submitted with this document and the corrected tests through the restricted `push_files.py` helper on `feat/issue1-react-quote-fields`. Its exact commit/run/results are published in the authoritative job artifact `/home/hatch/workspace/distributed-harness/jobs/cpui-ci-fix/results/FIX-WORKER.result.md`; do not infer a green run from this pre-CI local record.

Investigation artifacts: `INVESTIGATION.md`, `FIX-DESIGN.md`, `CI-BASELINE.md` under that job's `results/`. Native desktop screenshots and live node/Zalo end-to-end behavior remain outside this CI correction's verification scope.
