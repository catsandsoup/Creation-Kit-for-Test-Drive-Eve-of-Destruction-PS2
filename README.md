# EOD Creation Kit

Standalone, multithreaded **100% Pure Rust** core with native OS UI shells (**SwiftUI** on macOS first, **WinUI 3** on Windows later) for *Test Drive: Eve of Destruction*.

## Specifications

- [CLAUDE.md](CLAUDE.md) — Agent constitution and hard structural rules
- [docs/EOD_CREATION_KIT_MASTER_SPEC.md](docs/EOD_CREATION_KIT_MASTER_SPEC.md) — Master architecture & product specification
- [docs/HARNESS_AND_LEDGER_SPEC.md](docs/HARNESS_AND_LEDGER_SPEC.md) — Harness bouncer, WF2 mirror, and parity ledger specification

## Developer Commands

```sh
cargo xtask sync-wf2-docs   # Mirror modding.wreckfestgame.com + extract video keyframes & contact sheets
cargo xtask harness-check   # Enforce repo guardrails (zero Python, root lock, 450-LOC cap, DAG, ledger, vocabulary)
cargo test --workspace      # Run all workspace unit and contract tests
```
