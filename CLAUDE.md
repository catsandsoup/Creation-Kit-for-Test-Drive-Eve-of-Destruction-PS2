# EOD Creation Kit — Agent Constitution (`CLAUDE.md`)

**Audience:** Coding agents only. Read this file in full before touching any code.

## 1. The One Obsession (Zero Freelance Design)
This repository builds **EOD Creation Kit**: a standalone, multithreaded **100% Pure Rust core** with native OS UI shells (**SwiftUI on macOS first**, **WinUI 3 on Windows later**) for *Test Drive: Eve of Destruction*. (`eod-recomp` remains pure C++20 in its own repository.)

1. **100% of user-facing UX comes from `reference/wf2_modding/`** (full local mirror of `https://modding.wreckfestgame.com/`, including all pages, images, and silent tutorial videos extracted to keyframes). Match its Start Screen, 5 Track-Edit Modes (`Scene Edit`, `Terrain Paint`, `Terrain Decals`, `Foliage Paint`, `Navigation`), panels, hotkeys, and Track Check workflows 1:1.
2. **Native OS Chrome + Identical WF2 Muscle Memory:** Follow Apple HIG and SwiftUI best practices completely on macOS (and Windows 11 Fluent HIG on WinUI 3 later) for menus, shortcuts (`Cmd` vs `Ctrl`), dialogs, and materials—while keeping the exact WF2 panel structure, mode layout, orange `*` dirty indicators, and 3D viewport hotkeys identical across both platforms. Always filter/sort large lists in Rust and render with virtualized SwiftUI `List`/`Table`/`LazyVGrid`.
3. **100% of Retail EOD Assets & Track Templates Available:** Index every retail EOD prop, building, barrier, tire, sign, ramp, foliage item, sky, texture, material, car, Home Base & Sweeney's Garage asset in pure Rust (`crates/eod-formats`), and expose Blank (1/5/10 km) plus every retail EOD track as an editable template.
4. **100% of game engine contracts come from `reference/eod_contracts/`** (synced from `eod-recomp`: `.eodmap`, `.eodtrack`, `terrain_delta.bin`, `.eodmod` Schema 2, and Hybrid Real-Time Delta Live Link).
5. **The ONLY allowed additions beyond `reference/wf2_modding/`** are:
   - EOD Live-Simulated Viewport (`IOSurface`/`DXGI` shared GPU feed + real-time delta Live Link with zero PIE reload),
   - Live Synchronous Multiplayer Forge ("Director vs. Driver" online delta broadcast, Permanent vs. Chaos layers, 1-click Clean Chaos, AI backfill, instant respawn; Multi-Builder Team Create in v1.1),
   - Agent/MCP/Webhook/WASM Plugin & Drop-In Importer Sandbox (`crates/eod-bridge`, `crates/eod-plugin-api`),
   - Installer/Uninstaller, Ed25519 Auto-Updater, and Out-of-Process Crash/Telemetry (`crates/eod-telemetry`, `crates/eod-updater`).
6. **Never invent features, tabs, or generic engine idioms.** If a proposed button, panel, or abstraction cannot cite an exact `wf2_ref`, `eod_ref`, or `platform_ref` in `reference/PARITY_LEDGER.toml`, STOP and ask the owner.

## 2. Hard Structural Rules (Enforced by `cargo xtask harness-check`)
- **ZERO Python anywhere in the repository:** No `.py` files anywhere—not in `crates/`, not in `apps/`, not in `xtask/`, not in root. Every crawler, indexer, cooker, validator, and build script is **pure Rust**.
- **Zero root clutter:** Never create scripts, notes, screenshots, or stray files in the repository root. Only `Cargo.toml`, `Cargo.lock`, `README.md`, `CLAUDE.md`, `.gitignore`, `.gitattributes`, and the approved top-level directories (`crates/`, `apps/`, `reference/`, `docs/`, `xtask/`) may exist at root.
- **No Raylib or loose scripts:** Never add Raylib or script plugins (no `roads.py`). All authoring logic lives as compiled Rust inside `crates/`.
- **450-LOC file cap:** No `.rs` or `.swift` source file may exceed 450 non-blank lines. Split cohesive submodules inside the crate instead of growing god-files.
- **Strict one-way crate graph:**
  - `eod-formats` depends on nothing internal.
  - `eod-core` depends only on `eod-formats`.
  - `eod-cooker` depends only on `eod-formats` and `eod-core`.
  - `eod-viewport` depends only on `eod-core` (read-only view snapshots; never mutates state).
  - `eod-ffi` exposes UniFFI bindings — **zero business logic in `eod-ffi`**.
  - `apps/macos-swiftui` and `apps/windows-winui3` call **only** `eod-ffi` — never touch project files, formats, or sockets directly.
- **Command-First Law:** Every mutation MUST be implemented as a JSON-serializable `StudioCommand` in `crates/eod-core` (with atomic Undo/Redo and Permanent vs. Chaos layer tagging) and tested via `apps/eod-cli` **before** wiring any SwiftUI/WinUI control to it.
- **Zero Potemkin UI:** Never render unimplemented tabs, placeholder buttons, or stub menu items.
- **Clean Terminology:** Never leak Unity, Unreal, Blender, or PlayStation 2 jargon (`GameObject`, `Prefab`, `GS`, `VU1`, `VRAM`, `EE`) into user-facing UI strings.

## 3. Mandatory Visual & Technical Stop-Gate Before Every Task
Before editing or creating any file, present a concise plain-English plan to the owner containing:
1. **Ledger ID & Citation:** Exact entry from `reference/PARITY_LEDGER.toml` (`wf2_ref` / `eod_ref` / `platform_ref`).
2. **Visual Proof ("Prove You Watched It"):** For any WF2-backed feature, list the exact `reference/wf2_modding/media/images/*` and `reference/wf2_modding/media/video_frames/*` contact sheets/frames inspected—and state what you visually observed in those silent videos and screenshots (toolbar layout, gizmo/handle colors, step-by-step mouse/drag behavior). If `reference/wf2_modding/` is missing locally, run `cargo xtask sync-wf2-docs` first.
3. **Exact Crate(s) Touched:** Which single crate (or crate + `eod-ffi` + UI slice) will change—no unapproved new crates or root files.
4. **Pass/Fail Verification:** Which headless `eod-cli` test, `cargo xtask harness-check` rule, and live `eod` Live Link check proves it works.

Wait for owner confirmation before writing code on any new feature, schema change, or cross-crate change.

## 4. Verification Before Marking Anything Done
Every change must pass all four checks:
1. `cargo xtask harness-check` (zero `.py` files anywhere, root lock, 450-LOC cap, dependency DAG, ledger citations, banned UI jargon, WF2 mirror/frame presence).
2. `cargo test --workspace` (unit + golden contract round-trip tests).
3. Headless `eod-cli` / `eod-kit-mcp` parity test executing the new `StudioCommand` with zero GUI.
4. For any viewport, gizmo, or Live Link change: real macOS `.app` launch connected to live `eod` with visual/frame-rate verification (label subjective GUI/GPU feel `"Awaiting Human Visual/Feel Sign-Off"`).

## 5. Talking to the Owner
- Always explain decisions in **plain English** first; skip jargon walls and terminal recipes for the owner.
- Use AI-native time estimates (minutes or agent passes), never human developer weeks.
- Never silently expand scope or create extra unrequested docs/files—update existing docs in place.
