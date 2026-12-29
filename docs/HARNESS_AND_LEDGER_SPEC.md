# EOD Creation Kit — Harness Bouncer & Parity Ledger Spec

This document defines the exact mechanical guardrails (`xtask/src/harness_check.rs`), the pure-Rust `modding.wreckfestgame.com` media/video mirror (`cargo xtask sync-wf2-docs`), and the starter traceability ledger (`reference/PARITY_LEDGER.toml`) that prevent coding agents from drifting, creating monoliths, or scattering files in `eod-creation-kit`.

## 1. Pure-Rust WF2 Website, Image & Silent-Video Mirror (`cargo xtask sync-wf2-docs`)

Implement `cargo xtask sync-wf2-docs` in **pure Rust** inside `xtask/` (zero Python) so every coding agent works from a complete local mirror of `https://modding.wreckfestgame.com/`—including all images and silent tutorial videos:

* **Crawl Scope:** Recursively fetch every HTML page under `https://modding.wreckfestgame.com/` plus every referenced `<img>`, `<video>`, `<source>`, and animated `.gif`/`.webp`.

* **Local Layout (gitignored & never bundled into `.app`):**

  * `reference/wf2_modding/pages/<slug>.md` — clean Markdown preserving image/video links to local paths.

  * `reference/wf2_modding/media/images/` — all downloaded screenshots and diagrams.

  * `reference/wf2_modding/media/videos/` — all downloaded `.mp4`/`.webm`/`.gif` clips (even when silent).

  * `reference/wf2_modding/media/video_frames/<video_stem>/` — automatically generated via `ffmpeg` invoked from `xtask` for every video:

    * Scene-change keyframes + 1 frame every 2 seconds (`frame_001.png`, `frame_002.png`, ...).

    * One stitched contact sheet (`contact_sheet.png`) per video so agents can visually inspect full UI/gizmo motion sequences without needing native video playback or audio transcripts.

  * `reference/wf2_modding/manifest.json` — SHA-256 index of every page, image, video, and extracted frame folder.

## 2. Mechanical CI Bouncer (`cargo xtask harness-check`)

Implement `cargo xtask harness-check` in pure Rust inside `xtask/` and run it on every commit and before any agent finishes a turn.

### Check 1: Root Directory Lock

* **Rule:** Only the following entries may exist at repo root:

  * Files: `Cargo.toml`, `Cargo.lock`, `CLAUDE.md`, `README.md`, `.gitignore`, `.gitattributes`

  * Directories: `crates`, `apps`, `reference`, `docs`, `xtask`, `.github`, `.git`

* **Failure:** Any stray script, note, screenshot, or extra folder at root fails the build immediately.

### Check 2: Global Zero-Python & Loose-Script Ban

* **Rule:** Walk the **entire repository** (excluding `.git/` and `target/`) and **fail immediately if any `.py` file exists anywhere**. Also ban `.sh` / `.bat` / `.command` scripts inside `crates/` and `apps/`. All tooling, crawlers, indexers, cookers, and plugins must be compiled Rust or sandboxed WASM. **Exception to add with the Blender add-on:** `.py` files under `apps/blender-addon/` only.

### Check 3: File Size Cap (Anti-Monolith Enforcer)

* **Rule:** Scan every `.rs` and `.swift` file under `crates/`, `apps/`, and `xtask/`.

* **Threshold:** Fail if any file exceeds **450 non-blank lines** (excluding generated UniFFI bindings under `**/generated/**`).

* **Exception Mechanism:** Only an explicit entry in `xtask/loc_allowlist.toml` with an owner-signed reason may bypass the cap.

### Check 4: Strict One-Way Crate Dependency Graph

Parse every `crates/*/Cargo.toml` and `apps/*/Cargo.toml` and assert:

| Crate / App | Allowed Internal Workspace Dependencies | 
| ----- | ----- | 
| `eod-formats` | *(none)* | 
| `eod-core` | `eod-formats` | 
| `eod-cooker` | `eod-formats`, `eod-core` | 
| `eod-viewport` | `eod-core` | 
| `eod-bridge` | `eod-formats`, `eod-core`, `eod-cooker` | 
| `eod-plugin-api` | `eod-formats`, `eod-core` | 
| `eod-telemetry` | *(none)* | 
| `eod-updater` | *(none)* | 
| `eod-ffi` | `eod-core`, `eod-cooker`, `eod-viewport`, `eod-bridge`, `eod-plugin-api`, `eod-telemetry`, `eod-updater` | 
| `apps/eod-cli` | `eod-formats`, `eod-core`, `eod-cooker`, `eod-bridge`, `eod-plugin-api` | 
| `apps/eod-kit-mcp` | `eod-bridge` | 
| `apps/eod-crash-reporter` | `eod-telemetry` | 

Any unauthorized edge fails CI immediately.

### Check 5: Traceability Ledger & Visual Mirror Sync

* **Rule:** Every `StudioCommand` enum variant in `crates/eod-core/src/commands/` and every top-level SwiftUI/WinUI panel or mode must carry a doc-comment tag: `/// ledger: <ID>` (for example `/// ledger: WF2-NAV-01`).

* **Verification:** `harness-check` asserts that:

  1. Every tag exists in `reference/PARITY_LEDGER.toml`.

  2. Its referenced `wf2_ref` file exists under `reference/wf2_modding/` (and every video linked on that page has extracted frames + `contact_sheet.png` under `media/video_frames/`).

  3. Its release bucket matches the active milestone (blocks unapproved v1.1/v2.0 scope creep during v1.0).

### Check 6: Anti-Drift UI Vocabulary Lint

* **Rule:** Scan user-facing UI string literals in `apps/macos-swiftui/` and `apps/windows-winui3/` and fail on banned generic-engine or PS2 terms (`GameObject`, `MonoBehaviour`, `Blueprint`, `GS `, `VU1`, `VRAM`, `EE `, `PS2`, `SLUS_`).

## 3. Starter `reference/PARITY_LEDGER.toml`

Place this file at `reference/PARITY_LEDGER.toml` when scaffolding the Empty Steel Frame. Every v1.0, v1.1, and v2.0 task must reference an ID from this ledger.

```
schema = 1
wf2_source_url = "https://modding.wreckfestgame.com/"

# --- WRECKFEST 2 1:1 CORE WORKFLOWS (v1.0) ---

[[item]]
id = "WF2-START-01"
title = "Start Screen, Blank Track (1/5/10km) & From Template (All Retail EOD Tracks)"
wf2_ref = "reference/wf2_modding/pages/start_project.md"
eod_ref = "reference/eod_contracts/eodproj.schema.json"
crates = ["eod-formats", "eod-core", "eod-ffi", "macos-swiftui"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-EDIT-01"
title = "5-Region Dark IDE Shell, 5 Track-Edit Modes, Orange * Dirty State & Save/Save All"
wf2_ref = "reference/wf2_modding/pages/edit_track.md"
eod_ref = "reference/eod_contracts/eodproj.schema.json"
crates = ["eod-core", "eod-ffi", "macos-swiftui"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-VIEW-01"
title = "Scene View Camera, Gizmos (Q/W/E/R, X, K, G/Alt+G), Ruler & Forge Piece Snapping"
wf2_ref = "reference/wf2_modding/pages/scene_view.md"
eod_ref = "reference/eod_contracts/live_link_delta.schema.json"
crates = ["eod-core", "eod-viewport", "eod-bridge"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-TERRAIN-01"
title = "Terrain Paint (Circle/Bitmap/Smooth/Fill) + Sculpt (Raise/Lower/Ramp) + 1-Bit Tunnel Holes"
wf2_ref = "reference/wf2_modding/pages/tutorial_terrain_paint.md"
eod_ref = "reference/eod_contracts/terrain_delta_eodtdlt1.md"
crates = ["eod-core", "eod-cooker", "eod-formats"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-DECALS-01"
title = "Terrain Decals Container, Priority Groups, Bend Handles & Material Drops"
wf2_ref = "reference/wf2_modding/pages/edit_track.md#terrain-decals"
eod_ref = "reference/eod_contracts/eodmap.schema.json"
crates = ["eod-core", "eod-cooker"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-FOLIAGE-01"
title = "Instanced Foliage Paint (Trees/Bushes/Rocks), Density/Size Wheels & Road Mask"
wf2_ref = "reference/wf2_modding/pages/edit_track.md#foliage-paint"
eod_ref = "reference/eod_contracts/eodmap.schema.json"
crates = ["eod-core", "eod-cooker"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-NAV-01"
title = "Navigation Road Spline, Sectors (Yellow/Orange Edges), Curve/Optimize, Alt Routes, Obstacles & Track Check"
wf2_ref = "reference/wf2_modding/pages/navigation.md"
eod_ref = "reference/eod_contracts/live_link_delta.schema.json"
crates = ["eod-core", "eod-cooker", "eod-bridge"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-SPLINE-01"
title = "Road Conformation (Cut-and-Fill Mountain Pass, Embankment, Bridge, Tunnel), Object Placer & Object Bend"
wf2_ref = "reference/wf2_modding/pages/splines.md"
eod_ref = "reference/eod_contracts/eodmap.schema.json"
crates = ["eod-core", "eod-cooker"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-IMPORT-01"
title = "Import Custom Models (.obj/.gltf/.fbx), Auto-Collision, Custom Materials/Surfaces & Day/Night Track"
wf2_ref = "reference/wf2_modding/pages/import_models.md"
eod_ref = "reference/eod_contracts/eodmod_schema2.md"
crates = ["eod-formats", "eod-cooker", "eod-core"]
release = "v1.0"
status = "planned"

[[item]]
id = "WF2-PUBLISH-01"
title = "Share Mod Packager (.eodmod Schema 2 with SHA-256 retail_refs & Preview Capture)"
wf2_ref = "reference/wf2_modding/pages/test_and_publish.md"
eod_ref = "reference/eod_contracts/eodmod_schema2.md"
crates = ["eod-formats", "eod-core"]
release = "v1.0"
status = "planned"

# --- EOD LIVE-SIMULATED VIEWPORT, MULTIPLAYER FORGE & ASSETS (v1.0) ---

[[item]]
id = "EOD-LIVE-01"
title = "Zero-Copy Shared GPU Viewport (IOSurface Metal / DXGI) + F4 Instant Edit/Drive Toggle"
eod_ref = "reference/eod_contracts/live_link_delta.schema.json"
crates = ["eod-bridge", "eod-viewport", "eod-ffi", "macos-swiftui"]
release = "v1.0"
status = "planned"

[[item]]
id = "EOD-LIVE-02"
title = "Real-Time Delta Live Link: Gizmo Physics Drop, 3,000-Prop Batch Spawn, Local BVH Shed Patch, Live AI Road Drag"
eod_ref = "reference/eod_contracts/live_link_delta.schema.json"
crates = ["eod-core", "eod-cooker", "eod-bridge"]
release = "v1.0"
status = "planned"

[[item]]
id = "EOD-LIVE-MP-01"
title = "v1 Live Synchronous Director-vs-Driver Lobby: Host Builds Roads/AI/Objects Live While Friends Drive in eod, AI Backfill & Clean Chaos"
eod_ref = "reference/eod_contracts/live_link_delta.schema.json"
crates = ["eod-core", "eod-bridge", "eod-viewport", "macos-swiftui"]
release = "v1.0"
status = "planned"

[[item]]
id = "EOD-RETAIL-01"
title = "Auto-Detect eod-recomp Install (+ 1-Click Download) & Pure-Rust Universal Retail EOD Asset Indexer (100% Assets + Thumbnails)"
eod_ref = "reference/eod_contracts/retail_assets.md"
crates = ["eod-formats", "eod-bridge", "eod-core"]
release = "v1.0"
status = "planned"

# --- AGENT, MCP, PLUGIN & PLATFORM LIFECYCLE (v1.0) ---

[[item]]
id = "PLAT-AGENT-01"
title = "Bundled eod-kit-mcp + Local Socket + 1-Click Local LLM Subscription Hooking (Claude/ChatGPT/Codex + API)"
platform_ref = "docs/EOD_CREATION_KIT_MASTER_SPEC.md#6"
crates = ["eod-bridge", "eod-kit-mcp", "macos-swiftui"]
release = "v1.0"
status = "planned"

[[item]]
id = "PLAT-PLUGIN-01"
title = "Sandboxed WASM Plugin Host, Webhooks & Drop-In Importer Sandbox (Agent-Built Rust/C++ Extractors for Wreckfest/Trackmania -> Live Game Import)"
platform_ref = "docs/EOD_CREATION_KIT_MASTER_SPEC.md#6"
crates = ["eod-plugin-api", "eod-bridge"]
release = "v1.0"
status = "planned"

[[item]]
id = "PLAT-DELIV-01"
title = "macOS .app/.dmg/.pkg Installer + Clean Uninstaller, Ed25519 Auto-Updater (10s Rollback), Out-of-Process Crash & Supabase Telemetry"
platform_ref = "docs/EOD_CREATION_KIT_MASTER_SPEC.md#7"
crates = ["eod-updater", "eod-telemetry", "eod-crash-reporter", "macos-swiftui"]
release = "v1.0"
status = "planned"

# --- DEFERRED RELEASES (BLOCKED IN v1.0 BY HARNESS) ---

[[item]]
id = "EOD-MODES-01"
title = "Modes, Career & Rules Tweaker (Wrangling Curves, NG+, Hardcore, Upgrade Trade-Offs, Advanced VALT/ILIN)"
eod_ref = "reference/eod_contracts/mode_rules_reserved.md"
crates = ["eod-core", "eod-formats"]
release = "v1.1"
status = "deferred"

[[item]]
id = "EOD-TEAM-01"
title = "v2 Simultaneous Multi-Builder Team Create: Concurrent Builders Switching Freely Between Driving & Dropping Rocks, Roles & Per-Object Soft Locking"
eod_ref = "reference/eod_contracts/team_lock_reserved.md"
crates = ["eod-core", "eod-bridge", "eod-viewport"]
release = "v2.0"
status = "deferred"

[[item]]
id = "EOD-KINETIC-01"
title = "Moving/Kinetic Track Contraptions (Car Cannons, Hammers, Launchers) & First-Class NASCAR/WF1-2 Porters"
eod_ref = "reference/eod_contracts/contraptions_reserved.md"
crates = ["eod-core", "eod-plugin-api", "eod-bridge"]
release = "v2.0"
status = "deferred"

```