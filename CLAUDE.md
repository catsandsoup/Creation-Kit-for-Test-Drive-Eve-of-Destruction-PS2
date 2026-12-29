# EOD Creation Kit — Agent Constitution (`CLAUDE.md`)

**Audience:** Coding agents only. Read this file in full before touching any code.

## 1. The One Obsession & Permanent Invariants (NEVER Violate)
This repository builds **EOD Creation Kit**: a standalone, multithreaded **100% Pure Rust core** with native OS UI shells (**SwiftUI on macOS first**, **WinUI 3 on Windows later**) for *Test Drive: Eve of Destruction*. (`eod-recomp` remains pure C++20 in its own repository.)

1. **100% of user-facing UX comes from `reference/wf2_modding/`** (full local mirror of `https://modding.wreckfestgame.com/`, including all pages, images, and silent tutorial videos extracted to keyframes). Match its Start Screen, 5 Track-Edit Modes (`Scene Edit`, `Terrain Paint`, `Terrain Decals`, `Foliage Paint`, `Navigation`), panels, hotkeys, and Track Check workflows 1:1.
2. **WF2 Brain, Native Pro-App Body (SwiftUI 6 on macOS / WinUI 3 on Windows) + Identical Cross-Platform State:** Mirror `reference/wf2_modding/` 1:1 for **workflow, panel structure, fields, and hotkeys ONLY**—NEVER copy WF2's boxy Windows styling, flat grey rectangles, or thick orange borders. On macOS, style every view like Apple's **Reality Composer Pro / Final Cut Pro** using **SwiftUI 6** + `reference/apple_hig/MACOS_HIG_AND_SWIFTUI_GUIDE.md`: `NavigationSplitView` + native `.inspector()`, translucent vibrancy materials over an edge-to-edge Metal viewport, floating translucent viewport HUD pills, `.formStyle(.grouped)`, continuous squircle cards (`style: .continuous`), `SF Pro` with `.monospacedDigit()` on all numeric readouts, restrained `.tint(.orange)` accents, and `.snappy`/`.smooth` spring animations. On Windows, apply the matching Windows 11 Fluent HIG in WinUI 3. Keep **100% identical online game state** across macOS and Windows—the thin UI shell is the only platform difference. Filter/sort large lists in Rust and render with virtualized `List`/`Table`/`LazyVGrid`.
3. **Universal 24/7 Asset Availability (Zero Silos):** Every single 3D model, texture, and textured model in *Eve of Destruction* (every retail map, Home Base, Sweeney's Garage, cars, skies, props, tiny or huge) MUST be indexed in pure Rust and available 24/7 on **every** blank template, custom map, and retail map.
4. **Universal Multiplayer Asset Sync ("Nobody Misses Anything"):** Mod CDN assets (`eod-mods`) are downloadable on demand inside the multiplayer editor and auto-download on all peers when placed; any local `.obj`/texture or agent-decompiled model/texture injected live MUST automatically stream to every connected player.
5. **Zero Artificial Limits & Full `mat4` Freedom:** No map size limit, no height limit, no road/spline limit, no AI car limit, no asset instance limit. Every placed asset supports full 4×4 affine transforms (move, rotate, non-uniform scale, and **skew/shear**) applied to both visuals and collision. All **invisible track & height-limit barriers** are individually selectable and deletable.
6. **100% of game engine contracts come from `reference/eod_contracts/`** (synced from `eod-recomp`: `.eodmap`, `.eodtrack`, `terrain_delta.bin`, `.eodmod` Schema 2, and Hybrid Real-Time Delta Live Link).
7. **Zero Loose Files / Single-Package Hierarchy:** Players and mod servers NEVER deal with loose scripts, models, or folders. Every distributed mod—whether a single `.eodmode`, a single car, or a multi-track/multi-car/multi-mode expansion—ships as **one single `.eodmod` USTAR package** (`mod.json` Schema 2 + `preview.png` + canonical post-cook `content/` tree). Builders work inside a single self-contained `.eodproj` bundle separating raw `source/` from post-cook `cooked/`.
8. **The ONLY allowed additions beyond `reference/wf2_modding/`** are: EOD Live-Simulated Viewport, Live Synchronous Multiplayer Forge (v1.0 Director-vs-Driver; v2.0 Simultaneous Multi-Builder), Agent/MCP/Webhook/WASM Plugin & Rust/C++ Drop-In Importer Sandbox, and Installer/Updater/Crash/Telemetry.
9. **Never invent features, tabs, or generic engine idioms.** If a proposed button, panel, or abstraction cannot cite an exact `wf2_ref`, `eod_ref`, or `platform_ref` in `reference/PARITY_LEDGER.toml`, STOP and ask the owner.

## 2. Hard Structural Rules (Enforced by `cargo xtask harness-check`)
- **ZERO Python anywhere in the repository:** No `.py` files anywhere—not in `crates/`, not in `apps/`, not in `xtask/`, not in root. Every crawler, indexer, cooker, validator, and build script is **pure Rust**. **Single owner-approved exception:** code that must run inside Blender may be Python, only under `apps/blender-addon/` (`WF2-BLENDER-01`, `WF2-BLENDER-LIVE-01`), kept to registering the add-on and calling Blender; prefer Rust or C++ for all heavy work.
- **Zero root clutter:** Only `Cargo.toml`, `Cargo.lock`, `README.md`, `CLAUDE.md`, `.gitignore`, `.gitattributes`, and approved top-level directories (`crates/`, `apps/`, `reference/`, `docs/`, `xtask/`) may exist at root.
- **No Raylib or loose scripts:** Never add Raylib or script plugins (no `roads.py`). All authoring logic lives as compiled Rust inside `crates/`.
- **450-LOC file cap:** No `.rs` or `.swift` source file may exceed 450 non-blank lines. Split cohesive submodules inside the crate instead of growing god-files.
- **Strict one-way crate graph:** `eod-formats` → `eod-core` → `eod-cooker` / `eod-viewport` / `eod-bridge` / `eod-plugin-api` → `eod-ffi` (zero business logic) → `apps/macos-swiftui` & `apps/windows-winui3` (UI calls `eod-ffi` only).
- **Command-First Law:** Every mutation MUST be implemented as a JSON-serializable `StudioCommand` in `crates/eod-core` (with atomic Undo/Redo and Permanent vs. Chaos layer tagging) and tested via `apps/eod-cli` **before** wiring any SwiftUI/WinUI control to it.
- **Zero Potemkin UI & Clean Terminology:** Never render unimplemented tabs/buttons or leak Unity, Unreal, Blender, or PS2 jargon (`GameObject`, `Prefab`, `GS`, `VU1`, `VRAM`, `EE`) into UI strings.

## 3. Mandatory Visual & Technical Stop-Gate Before Every Task
Before editing or creating any file, present a concise plain-English plan to the owner containing:
1. **Ledger ID & Citation:** Exact entry from `reference/PARITY_LEDGER.toml` (`wf2_ref` / `eod_ref` / `platform_ref`) and its `slice_kind` (`core` | `port_cooker` | `ui_swiftui` | `bridge_sync`).
2. **Visual Proof ("Prove You Watched It"):** For any WF2-backed feature, list the exact `reference/wf2_modding/media/images/*` and `reference/wf2_modding/media/video_frames/*` contact sheets/frames inspected—and state what you visually observed in those silent videos and screenshots. If `reference/wf2_modding/` is missing locally, run `cargo xtask sync-wf2-docs` first.
3. **Exact Crate(s) Touched:** Which single crate (or crate + `eod-ffi` + UI slice) will change—no unapproved new crates or root files.
4. **Domain-Specific Pass/Fail Criteria & `verify_tests`:** Concrete, measurable criteria tailored to `slice_kind` (never generic "compiles" filler) plus the exact Rust `#[test]`, benchmark, or `eod-cli` checks that will prove them:
   - `port_cooker`: **Outcome parity** (matches `eod-recomp` golden output), **Speed** (benchmark <= C++ baseline or spec latency budget), and **Stability** (malformed-input / zero-panic test).
   - `ui_swiftui`: **Apple HIG & Swift 6 compliance** (`reference/apple_hig/MACOS_HIG_AND_SWIFTUI_GUIDE.md`, Swift 6 strict concurrency / zero main-thread blocking, "WF2 Brain, Apple Pro-App Body", native spring animations + Reduce Motion support) + `human_signoff = true`.
   - `bridge_sync`: **Latency/frame-rate budget**, **zero PIE reload**, and **zero missing assets / state parity**.
   - `core`: **Golden round-trip**, **atomic Undo/Redo**, and **headless `eod-cli` parity**.

Wait for owner confirmation before writing code on any new feature, schema change, or cross-crate change.

## 4. Verification Before Marking Anything Done
Every change must pass all five checks (tiny bugfixes/refactors that do not add or complete a ledger item stay exempt from ledger `done` gates):
1. `cargo xtask harness-check` (all 7 guardrails: root lock, zero `.py`/loose scripts, 450-LOC cap, dependency DAG, ledger citations + domain-specific `pass_criteria`, `verify_tests`, paired `negative_tests` & `qa_probes` registry coverage, `human_signoff` for `ui_swiftui`, UI vocabulary lint, and Anti-Cheat Test Lint over `crates/`, `apps/`, and `xtask/src/qa_gate/` banning zero-assertion tests, `assert!(true)`, `#[ignore]`, `todo!()`/`unimplemented!()`, `mock_` in integration/E2E/QA probes, and unapproved edits/deletions to `tests/fixtures/`).
2. `cargo test --workspace` (unit + golden contract round-trip + paired negative/corrupt-input tests).
3. Headless `eod-cli` / `eod-kit-mcp` parity test executing the new `StudioCommand` with zero GUI.
4. Automated E2E QA Gate: run `cargo xtask qa-gate` for every slice and `cargo xtask qa-gate --release` (including cold retail index, `bundle-macos`, `otool -L`, `plutil -lint`, and Finder stripped-env `EODCreationKit --qa-smoke`) before handing any test build, pre-release, or release to the owner. Collect and fix **all** failures and re-run until exit code `0` (if the exact same `failure_fingerprint` repeats 3 consecutive passes, stop and escalate to the owner).
5. For any `ui_swiftui` or viewport/gizmo/Live Link change: real macOS `.app` visual/feel verification (`human_signoff = true` required before marking `ui_swiftui` items `done`; label subjective GUI/GPU feel `"Awaiting Human Visual/Feel Sign-Off"`).

## 5. Talking to the Owner
- Always explain decisions in **plain English** first; skip jargon walls and terminal recipes for the owner.
- Use AI-native time estimates (minutes or agent passes), never human developer weeks.
- Never silently expand scope or create extra unrequested docs/files—update existing docs in place.
