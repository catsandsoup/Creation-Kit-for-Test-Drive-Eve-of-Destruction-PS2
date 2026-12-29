# EOD Creation Kit — Master Architecture & Product Specification

**Status:** Locked End-to-End Baseline (Product, Live Multiplayer Forge, Data Contracts, Architecture, Delivery & Harness Complete)  
**Target Repo:** Standalone repository (`eod-creation-kit`)  
**Language Split (Locked):** **100% Pure Rust Core** + Native **SwiftUI** (macOS Apple Silicon `.app`/`.dmg`/`.pkg` — perfected first) and **WinUI 3** (Windows x64 MSI/MSIX — built second on the identical Rust core). **`eod-recomp` stays 100% Pure C++20.** **Zero Python anywhere.**  
**Primary UX Authority:** [Wreckfest 2 Community Editor Documentation](https://modding.wreckfestgame.com/) (`reference/wf2_modding/`, full mirror including images and silent tutorial video keyframes)  
**Engine Runtime Authority:** `eod-recomp` (separate game repository; never bundled, auto-detected with 1-click download prompt if missing)

## 1. Product Vision (WHO / WHY / WHAT / WHERE / HOW)

### Mission
Turn solitary track modding into an instant social sandbox for *Test Drive: Eve of Destruction*. Deliver one fast, zero-dependency desktop studio that follows the **Wreckfest 2 Community Editor** (`modding.wreckfestgame.com`) 1:1 while letting Discord friends jump straight into a live online world builder—driving while you build in v1.0, and building/driving/sabotaging simultaneously in v2.0.

### Target Audience (WHO)
1. **The Sandbox Chaos Builder & Discord Host (Primary / Default UI):** Players who love Halo Forge, Trackmania, Garry's Mod, and Wreckfest. Instead of sitting alone making a track nobody might play, they bring Discord friends straight into a live session—keeping full keyboard-and-mouse editor precision while friends stay on controller or wheel.
2. **The Remix & Nostalgia Tinkerer:** Veteran *Eve of Destruction* fans connecting retail tracks with Forza Horizon–style roads, remixing retail track templates, or tweaking Wrangling/Career rules (v1.1).
3. **League Hosts, Streamers & AI-Assisted Porters:** Creators balancing custom circuits live with testers on voice chat, streamers running "my friend builds and sabotages the track while I drive" sessions, and players using whatever LLM subscription they already pay for (Claude, ChatGPT/Codex, etc.) to drop Wreckfest, Trackmania, or NASCAR files straight into the Kit for live import.

### Value Proposition (WHY & WHAT)
- **v1.0 — Live Synchronous "Director vs. Driver":** One creator has EOD Creation Kit open placing roads, AI routes, props, and hazards while Discord friends drive around that live track in `eod` with zero manual downloads and AI grid backfill.
- **v2.0 — Simultaneous Multi-Builder Team Create:** Multiple users build the same track simultaneously and can switch to driving at any second (`F4`)—or switch right back to Builder to drop a rock on a friend's roof—with Garry's Mod / UEFN–style permissions and per-object locking.
- **Native LLM Subscription Hooking & Live Drop-In Importer:** Connects directly to whatever LLM agent the user already pays for (using their existing subscription tokens, plus API support). Drop a Wreckfest or Trackmania car/track file onto the Kit and the agent builds bespoke **Rust or C++** extractor tooling in a sandbox and **imports it live straight into the running game**.
- **Complete EOD Asset & Template Library Out of the Box:** Every retail EOD prop, building, barrier, tire, sign, ramp, foliage item, sky, texture, material, car, Home Base & Sweeney's Garage asset is auto-indexed in pure Rust with thumbnails and auto-collision—plus Blank (1/5/10 km) and every retail EOD track available as an editable template.

### The Ironclad UX Rule & Only Four Additions Beyond Wreckfest 2
Coding agents **must not** invent editor paradigms, generic Unity/Unreal/Blender abstractions, or extra unrequested tabs. **100% of user-facing authoring UX** follows `reference/wf2_modding/` verbatim (with native Apple HIG / SwiftUI chrome on macOS and Windows 11 Fluent HIG on WinUI 3 later). The **only four additions** beyond Wreckfest 2 are:
1. **EOD Live-Simulated Viewport:** Live `eod-recomp` running directly inside the viewport via zero-copy shared GPU texture (`IOSurface` on macOS Metal; `DXGI Shared Handle` on Windows) with Rust `wgpu` drawing 3D gizmos, splines, and snap guides on top—supporting real-time delta mutations with **zero PIE reload**.
2. **Live Synchronous Multiplayer Forge ("Director vs. Driver" in v1.0; Simultaneous Multi-Builder + Instant Drive/Build Switching in v2.0):** Host-authoritative real-time delta broadcast to online `eod` drivers, Permanent Track vs. Temporary Chaos layer separation, 1-click **Clean Chaos**, AI grid backfill, instant Trackmania-style driver respawn, driver ping markers, and Garry's Mod / UEFN–style roles + per-object locking (v2.0).
3. **Agent, MCP & Drop-In Importer Layer:** Bundled `eod-kit-mcp` + local IPC socket hooking into whatever LLM agent the user already pays for (Claude Code, Claude Desktop, Codex CLI, ChatGPT Desktop subscriptions + API key support), lifecycle webhooks, a sandboxed WASM plugin host, and an isolated **Importer Sandbox** where the agent builds bespoke **Rust or C++** extractors for dropped files (e.g., Wreckfest or Trackmania cars/tracks) and imports them **live** into the running game via MCP.
4. **Production Delivery & Lifecycle:** Sealed native `.app`/`.dmg`/`.pkg` (macOS) and MSI/MSIX (Windows) with clean uninstaller, Ed25519-signed GitHub Releases auto-updater with 10-second crash rollback, and out-of-process crash minidump + Supabase telemetry (`k >= 3` privacy).

### Explicit Non-Goals
- **Zero Python in the Kit** (single owner-approved exception: the Blender add-on and commands under `apps/blender-addon/`; no other `.py` tools, crawlers, converters, or script plugins; no `roads.py`).
- No Raylib, no built-in 3D mesh modeling or Photoshop-style image editing (users import `.obj`/`.gltf`/`.fbx` and textures).
- No bundling a copy of `eod` inside the Creation Kit installer.
- No Potemkin UI: never render unimplemented tabs, greyed-out future buttons, or stub menus.

## 2. 1:1 Wreckfest 2 Guide-to-System Mapping

Every user-facing workflow maps directly to an official guide on `modding.wreckfestgame.com` and compiles into a dedicated Rust crate:

| WF2 Guide (`modding.wreckfestgame.com`) | User-Facing Behavior in EOD Creation Kit | Owning Rust Crate(s) | Release |
| :--- | :--- | :--- | :--- |
| **Start a Project** (`start_project.html`) | Start Screen, Blank Track (1/5/10 km flat grid) & **From Template (every retail EOD track)**, Project/Mod Settings, Track Settings, Menu Pictures (Draw From Navigation Spline / Capture From Scene View). | `eod-core`, `eod-formats` | v1.0 |
| **Edit a Track** (`edit_track.html`) | 5-region dark IDE, 5 Track-Edit Modes (`Scene Edit`, `Terrain Paint`, `Terrain Decals`, `Foliage Paint`, `Navigation`), orange `*` unsaved indicators, `Cmd/Ctrl+S`, Duplicate Track (copy/share). | `eod-core`, `apps/macos-swiftui` | v1.0 |
| **Scene View & Universal EOD Asset Library** | Live `eod-recomp` shared GPU viewport + Rust `wgpu` overlay (`RMB+WASD`, `Q/W/E/R`, `X`, `K`, `G`/`Alt+G`, `H`, `F4`, 3D Ruler, Forge snapping) + **100% indexed retail EOD Asset Library** (all tracks, Home Base, Sweeney's Garage, cars, props, skies, materials; raw sub-meshes hidden by default). | `eod-viewport`, `eod-bridge`, `eod-formats` | v1.0 |
| **Terrain Paint & Sculpt** (`tutorial_terrain_paint.html`) | Layer paint (Circle, Bitmap, Smooth, Flood-fill) + Terrain Sculpt (Raise, Lower, Smooth, Flatten, Ramp) + **1-bit Terrain Hole Brush** for tunnel portals. | `eod-core`, `eod-cooker` | v1.0 |
| **Terrain Decals** (`edit_track.html`) | Decal container, ordered list with groups, priority stacking, Move/Rotate + bend handles, drag-drop materials from Asset Library. | `eod-core`, `eod-cooker` | v1.0 |
| **Foliage Paint** (`edit_track.html`) | Instanced scatter painter (trees, bushes, rocks, clutter) with `Shift+Wheel` brush size, `Ctrl+Wheel` density scale, slope limits, and road-avoidance mask; stored outside Scene Hierarchy. | `eod-core`, `eod-cooker` | v1.0 |
| **Navigation** (`navigation.html`, `tutorial_spline.html`) | Road spline & AI sectors, yellow race edges / orange outer edges, Curve tool, Optimize, Alt routes (pink diamonds), AI obstacles, Start line, Checkpoints, Starting grid, Track Check (Track Doctor) with click-to-jump, **live mid-race editing without reload**. | `eod-core`, `eod-cooker`, `eod-bridge` | v1.0 |
| **Splines, Object Placer & Object Bend** | Generic splines + 4 road conformation modes (Mountain Cut-and-Fill, Embankment, Bridge/Viaduct, Tunnel portals) + place cones/tires/fences along splines + bend walls/curbs along curves. | `eod-core`, `eod-cooker` | v1.0 |
| **Bring In Your Own Models & Surfaces** | Drag-drop `.obj` / `.gltf` / `.fbx` & custom materials → auto-collision BVH + EOD surface physics mapping (Asphalt, Dirt, Mud, Grass, Rock, Sand, Ice, Metal) + Day/Night lighting track. | `eod-formats`, `eod-cooker` | v1.0 |
| **Blender 3.1 Round-Trip** (extends Bring In Your Own Models; `WF2-BLENDER-01`) | 1-click Export Track Scene to `.glb` (optional `.blend`) with named meshes, packed textures and guides for AI splines, start grid and barriers → edit in Blender → clean Re-Import that keeps AI splines, checkpoints and `.eodmode` data. Then **live two-way sync** with Blender (`WF2-BLENDER-LIVE-01`). See Section 3. | `eod-formats`, `eod-cooker`, `eod-core` | v1.0 |
| **Test, Live Director-vs-Driver Lobby & Publish** | Instant `F4` live drive + **v1.0 Live Synchronous "Director vs. Driver" Online Lobby** (host edits roads/AI/objects live while friends drive in `eod` with zero downloads, AI backfill, 1-click Clean Chaos, instant respawn) + Track Check + `.eodmod` Schema 2 export. | `eod-formats`, `eod-bridge` | v1.0 |
| **Modes, Career & Rules Tweaker** | Visual clone/edit of Wrangling & event scoring curves, 2-car targets, New Game+, Hardcore toggle, upgrade stat trade-offs, class mixing, planned Eve announcer queues, internal vehicle stats, Advanced `VALT`/`ILIN`/`SETU` tables. | `eod-core`, `eod-formats` | v1.1 |
| **Simultaneous Multi-Builder Team Create** | **v2.0** Multiple Creation Kit users build the same track simultaneously, switch to driving (`F4`) or back to dropping rocks on friends at any instant, with Garry's Mod / UEFN roles (`Director`, `Co-Builder`, `Driver`, `Spectator`) and per-object colored soft locking. | `eod-core`, `eod-bridge`, `eod-viewport` | v2.0 |
| **Porters & Kinetic Contraptions** | First-class NASCAR & Wreckfest 1/2 importers, parametric moving machinery (car cannons, swinging hammers, launch pads, impulse triggers), vehicle handling studio. | `eod-core`, `eod-plugin-api`, `eod-bridge` | v2.0 |

## 3. Shared Data Contracts & Project Versioning

Neither repository imports source files from the other. Both validate against frozen golden fixtures in `crates/eod-formats/tests/fixtures/`:

1. **Authoring Project (`.eodproj`) — Versioned Creation Kit Source:**
   - Mandatory `schema_version: u32` with automatic forward-migration chain (`v1 → v2 → v3`) and automatic `.bak` backup before upgrading older projects.
   - Rotating 60-second background autosave + Recycle Bin soft-delete.
   - **Permanent Track Layer vs. Temporary Chaos Layer:** Every entity carries `layer: Permanent | Chaos`. `Permanent` entities save their placed **home transforms** to `.eodproj`; `Chaos` entities (boulders, 3,000-haybale bursts, sabotage sheds) never pollute the saved track unless the user explicitly clicks **Freeze Chaos into Track**, and **Clean Chaos** wipes all temporary clutter across every connected player in 1 click.
2. **Playable Map (`.eodmap` + `.eodtrack`) — Existing `eod-recomp` Contract:** Matches `runtime/vfs/custom_map.h` (`title`, `author`, `sha256`, `visual_track`, spawns, checkpoints, finish gates, AI waypoints, geometry, and `CustomMapCollision` BVH).
3. **Terrain & Open-World Delta (`open_world_layout.json` + `terrain_delta.bin`):** Matches `tools/native_kit/open_world.h` (`EODTDLT1` magic, `grid_n`, `extent_m`, `height_delta`, `surface_override`) extended with a backward-compatible **1-bit terrain hole mask** for tunnel portals, plus seam-audit metrics (`void_gaps`, `terrain_clips`, `portal_snaps`, `worst_seam_step_m`).
4. **Mod Package (`.eodmod` / `mod.json` Schema 2) — Existing `eod-recomp` Contract:** Matches `runtime/mods/mod_types.h` (32-hex permanent `id`, `version`, `kind`, `retail_refs` SHA-256 hashes pointing to the user's shared `eod-recomp` retail disc folder with zero duplicate storage, `files[]` SHA-256 entries, and `preview.png`).
5. **Hybrid Real-Time Delta Live Link & Multiplayer Broadcast (`127.0.0.1:47777` + Shared GPU Texture):**
   - **Hybrid Wire Format:** Lightweight control & MCP messages use length-prefixed JSON (`sim.mode`, `entity.grab`, `chaos.clean`, `lobby.role`), while bulk payloads (`entity.batch_spawn`, `spline.patch_segment`, `collider.patch_chunk`, `asset.hot_inject`) use **compact little-endian binary frames** over the same TCP pipe so 3,000 haybales, live road drags, or live-imported foreign cars never stall frame pacing.
   - **Zero-Copy Shared Surface (`viewport.attach_surface`):** `IOSurface` on macOS Metal / `DXGI Shared Handle` on Windows + synchronized camera matrix.
   - **Live Delta Operations (Host-Authoritative & Broadcastable):** `entity.spawn` / `entity.batch_spawn` (tagged `Permanent` or `Chaos`; 1 burst = 1 atomic undo step), `entity.grab` / `entity.transform` (60 Hz weightless) / `entity.release` (hands back to physics), `collider.patch_chunk` (`<2ms` local BVH patch), `spline.patch_segment` + `nav.patch_route` (mid-race road + AI waypoint update with zero reload), `asset.hot_inject` (injects a newly converted car/prop live into the active session), `chaos.clean` (1-click clutter wipe across all clients), `driver.ping`, `lobby.sync_log` (late-joiner delta catch-up), and `sim.mode` (`edit_live` | `edit_paused` | `drive`).

*(Reserved schemas for v1.1/v2.0: `team_lock.json`, `mode_rules.json`, `career_preset.json`, `contraptions.json`.)*

### Blender 3.1 Round-Trip (`WF2-BLENDER-01`)
*Status: planned for v1.0; not built yet. Tracked and enforced through `reference/PARITY_LEDGER.toml`.*

**Jobs To Be Done (JTBD)**
1. **Edit the whole track in Blender:** *"When a shape is easier to model in Blender, let me export the track in one click and open it with every object named and textured, so I can start work without repairing anything."*
2. **Bring it back safely:** *"When I finish in Blender, let me bring my changes back without losing the AI racing lines, checkpoints or game modes I already set up."*
3. **See what I am building around:** *"While I am in Blender, show me the racing lines, start grid and barriers as guides, so I do not model something in the way."*

**Functional Requirements (`FR-BLENDER-01` – `FR-BLENDER-06`)**
- **`FR-BLENDER-01` Export Track Scene:** 1 click (and `eod-cli export-blender`) writes `.eodproj/source/tracks/<slug>/blender/<slug>.glb`, with separate named meshes, materials and packed textures.
- **`FR-BLENDER-02` Optional `.blend`:** When Blender 3.1 is installed, its command line can also save `<slug>.blend` beside the `.glb`. Without Blender, `.glb` export still works.
- **`FR-BLENDER-03` Guides:** AI splines, start grid and barriers are exported as named, non-renderable guides. They are reference only: re-import never turns them into track geometry.
- **`FR-BLENDER-04` Clean Re-Import:** Matches objects by a stable id, then by name when Blender's export dropped the id (it does unless Custom Properties is ticked), and asks when unsure. It updates geometry, textures and auto-BVH collision. Shows added, changed and removed objects before applying.
- **`FR-BLENDER-05` Preserve Authoring Data:** Re-import never changes AI splines, checkpoints or `.eodmode` data.
- **`FR-BLENDER-06` Command First:** Export and re-import are commands in `eod-core`, tested through `eod-cli` before any button exists. Re-import is 1 atomic Undo step.

**Non-Functional Requirements (`NFR-BLENDER-01` – `NFR-BLENDER-05`)**
- **`NFR-BLENDER-01` Speed:** Full retail track exports in `<5s` and re-imports in `<10s` on Apple Silicon, excluding Blender's start-up. The window never freezes and the work can be cancelled.
- **`NFR-BLENDER-02` Accuracy:** An unedited round trip keeps names, triangle counts and textures, and positions within 1 mm. Axis and handedness conversion is undone exactly.
- **`NFR-BLENDER-03` Safety:** A bad file changes nothing in the project and gives a plain-English reason. No panics.
- **`NFR-BLENDER-04` Retail content stays local:** Exports may contain retail models and textures, so the `blender/` folder is never packed into a `.eodmod`, uploaded or synced to other players.
- **`NFR-BLENDER-05` Rust first:** The `.glb` reader and writer are Rust. Python is used only to drive Blender (tests and `.blend` saving). Blender is an optional outside program, never bundled.

**QA Testing**
| Check | Proves | Where |
| :--- | :--- | :--- |
| Round trip | Names, meshes, packed textures and guides survive; collision is rebuilt | `cargo test` |
| Preservation | AI splines, checkpoints and modes are identical after re-import; 1 Undo restores everything | `cargo test` |
| Bad input | Corrupt/truncated `.glb`, missing texture, invalid UVs, NaN/oversized transforms are refused and the project is untouched | paired negative tests |
| Real Blender | `wf2_blender31_roundtrip_export_and_reimport` opens the export in `/Applications/Blender 3.1.app --background`, edits it, saves it, and re-imports the result; also saves and reopens the `.blend` | `cargo xtask qa-gate` |
| Fresh machine | The probe reports `precondition_missing` (exit code 2) only when Blender 3.1 is not installed; any other problem is a failure | `cargo xtask qa-gate` |
| By eye | The exported track looks right in Blender and the re-import looks right in the running game | Owner, before `done` |

### Live Blender Sync (`WF2-BLENDER-LIVE-01`)
*Status: planned for v1.0, after `WF2-BLENDER-01`; not built yet. The speed figures are targets, not measurements.*

**Jobs To Be Done (JTBD)**
1. **Shape and drive at the same time:** *"When I reshape a ramp in Blender, let me see it in the running game straight away and drive over it, with no export or import."*
2. **Work from either side:** *"When I move something in the Kit, show it in Blender too, so I never wonder which copy is right."*
3. **Not lose work:** *"If Blender or the Kit closes or crashes, let me reconnect and carry on with nothing lost."*

**Functional Requirements (`FR-BLIVE-01` – `FR-BLIVE-07`)**
- **`FR-BLIVE-01` Start in 1 click:** **Edit Live in Blender** asks once to install the add-on, opens Blender with the track and connects. Both sides show Connected, Reconnecting or Disconnected.
- **`FR-BLIVE-02` Blender → Kit and game:** Move, rotate, scale, mesh, material, texture, add, duplicate and delete appear live, with collision rebuilt.
- **`FR-BLIVE-03` Kit → Blender:** The same edits made in the Kit appear in Blender. AI splines, start grid and barriers update as guides and cannot be edited from Blender.
- **`FR-BLIVE-04` One editor per object:** While one side is changing an object it is locked on the other. If both changed it while disconnected, the user chooses which to keep.
- **`FR-BLIVE-05` Undo:** One finished drag or mesh edit is 1 Undo step in the Kit. Undo on either side updates the other, and updates never echo back.
- **`FR-BLIVE-06` Reconnect:** After a drop or crash, the two sides compare and send only the differences.
- **`FR-BLIVE-07` Fallback:** Export and Re-Import (`WF2-BLENDER-01`) keep working without the add-on.

**Non-Functional Requirements (`NFR-BLIVE-01` – `NFR-BLIVE-05`)**
- **`NFR-BLIVE-01` Speed:** Object moves in `<100ms` and mesh edits up to 50,000 triangles in `<500ms` (p95), with the game at `>=60 FPS` and no freezing in Blender.
- **`NFR-BLIVE-02` Rust first:** Python only registers the add-on and calls Blender's own functions. Comparing, packing, sending and checking data is Rust, handed over in bulk and never vertex by vertex in Python. If Blender refuses to load the Rust library, a separate Rust helper process does that work.
- **`NFR-BLIVE-03` Private:** Only this computer can connect, using a one-time key. Nothing goes online.
- **`NFR-BLIVE-04` Safe:** Bad data is refused with a plain-English reason and changes nothing.
- **`NFR-BLIVE-05` Nothing to install but Blender:** The add-on uses Blender's built-in Python. The Kit carries the small add-on file but never runs Python itself.

**QA Testing**
| Check | Proves | Where |
| :--- | :--- | :--- |
| Two-way edits | Each kind of edit arrives both ways without echo; splines, checkpoints and modes are identical | `cargo test` |
| Bad input | Wrong key, NaN, truncated or oversized updates are refused; a crash mid-edit keeps the project intact | paired negative tests |
| Real Blender and game | `wf2_blender31_live_two_way_sync` runs real Blender 3.1, the Kit core and the real game together, edits from both sides, drops the connection, reconnects, compares state and measures speed | `cargo xtask qa-gate` |
| Fresh machine | `precondition_missing` (exit code 2) only when Blender 3.1 is not installed | `cargo xtask qa-gate` |
| By eye | Drag, sculpt and drive feels immediate, with no jumps or flicker | Owner, before `done` |

## 4. Anti-Monolith Pure-Rust Core, Threading & Native UI Architecture

### Why Pure Rust Core + Pure C++20 Game Engine (Zero Python)
`eod-recomp` stays pure C++20; `eod-creation-kit` is **100% pure Rust** (`crates/` + `xtask/`) with thin native OS UI shells (`SwiftUI` on macOS first, `WinUI 3` on Windows second). Rust's Cargo workspace enforces one-way crate boundaries at compile time—physically preventing LLMs from recreating flat monoliths—while providing memory safety, `rayon` multithreading for sub-150ms live cooking, and clean UniFFI bindings to Swift and C#.

### Single-Owner Threading Model
- **`eod-core` is the single owner of truth.** Every edit flows through the typed `StudioCommand` bus on `eod-core`.
- **Immutable Snapshots Out:** After applying a command, `eod-core` publishes read-only `Arc<SceneSnapshot>` views to `eod-viewport` (rendering at 60–120 Hz) and background `rayon` cook workers (`eod-cooker`).
- **Thin Native UI Shells:** SwiftUI (`apps/macos-swiftui`) and WinUI 3 (`apps/windows-winui3`) never hold mutable pointers to Rust scene data, never touch disk directly, and render large lists (Universal EOD Asset Library, Scene Hierarchy) via virtualized `List`/`Table`/`LazyVGrid` backed by Rust-side search/sorting.

### Workspace Layout & One-Way Dependency DAG

| Path | Responsibility | Forbidden Dependencies |
| :--- | :--- | :--- |
| `crates/eod-formats` | Pure Rust parsers/writers, retail `.TRK`/disc Universal Asset Indexer & thumbnail cache, `schema_version` migrations for `.eodproj`, `.eodmap`, `.eodtrack`, `.eodmod`, `EODTDLT1`. | No UI, no GPU, no networking, no async |
| `crates/eod-core` | Single-owner scene graph, WF2 5-mode state, Permanent vs. Chaos layers, `StudioCommand` bus, atomic Undo/Redo, Track Doctor, autosave. | No UI, no GPU, no OS file dialogs |
| `crates/eod-cooker` | Multithreaded (`rayon`) spline roads/bridges/tunnels, terrain/holes, BVH, foliage scatter, texture compression. | No UI, no GPU |
| `crates/eod-viewport` | `wgpu` overlay renderer (gizmos, splines, snap guides, driver pings, lock outlines) over shared GPU game surface. | Never mutates document state |
| `crates/eod-bridge` | Hybrid JSON/binary Live Link TCP client, live multiplayer lobby delta sync, `eod` process supervisor, Agent socket, MCP handler, webhooks. | No UI |
| `crates/eod-plugin-api` | `StudioPlugin` traits, JSON-schema DTOs (`schemars`), `wasmtime` WASM host, Rust/C++ Importer Sandbox supervisor. | No UI or private core structs |
| `crates/eod-ffi` | UniFFI exported facade (`dispatch(cmd)`, `query()`, `attach_surface()`) generating Swift & C# bindings. | Zero business logic |
| `crates/eod-telemetry` | Structured tracing, crash minidump capture, last-25-command breadcrumbs, Supabase uploader (`k >= 3`). | No editor document or UI coupling |
| `crates/eod-updater` | Ed25519-signed GitHub Releases manifest check, background download, atomic swap, 10s crash rollback. | No editor document or UI coupling |
| `apps/macos-swiftui` | Native SwiftUI `.app` shell + `.dmg`/`.pkg` bundler (perfected first). | Calls `eod-ffi` only |
| `apps/windows-winui3` | Native WinUI 3 shell + MSI/MSIX bundler (built after macOS v1.0). | Calls `eod-ffi` only |
| `apps/eod-kit-mcp` | Thin bundled MCP stdio/HTTP bridge connecting Claude/ChatGPT/Codex to the live Creation Kit socket. | No UI |
| `apps/eod-cli` | Headless CLI proving 100% of `StudioCommand`s run with zero GUI/GPU dependencies. | No UI, no GPU |
| `apps/eod-crash-reporter` | Out-of-process crash reporter bundled inside `.app` / installer. | No editor crates |
| `xtask` | Pure Rust `cargo xtask sync-wf2-docs` and `cargo xtask harness-check`. | Build tooling only |

## 5. End-to-End UX Flows (Onboarding, Recovery & Live Social Loop)

### First-60-Seconds Onboarding Flow
1. Open `EOD Creation Kit.app` → auto-find `eod-recomp` (or 1-click **Download `eod`** if missing).
2. Auto-link `eod-recomp`'s retail disc folder and run the fast multithreaded Rust **Universal EOD Asset Indexer** (every retail track template, prop, car, Home Base/Garage piece, sky, and material ready to drag-drop).
3. One-screen opt-in consent for anonymous usage stats and crash reports + optional 1-click **"Connect Local Claude / ChatGPT"**.
4. Land on the WF2 Start Screen with **"Open Live Playground (10 AI Cars)"**, **"Host Live Forge Lobby (Invite Friends)"**, **Blank Track**, and **From Template (All Retail EOD Tracks)**.

### Failure & Recovery UX (No Silent Failures)
- **`eod` Crashes Mid-Chaos:** Creation Kit stays open with zero lost work, shows **"Game crashed — Relaunch & Re-sync"**, and pushes the exact unsaved world into a fresh `eod` process in ~1 second.
- **Oversized `.obj` Import (>250k tris):** Non-blocking toast offering 1-click auto-decimation or "Keep High-Poly Anyway".
- **Invalid Road Spline (Too Sharp):** Matches WF2—spline turns orange, refuses invalid sector generation, reverts cleanly on release, and shows a Track Check tooltip.
- **Failed Agent Importer:** Sandbox subprocess times out or exits cleanly with a readable error log; the open `.eodproj` is never partially mutated.

### Live Social & Sharing Loop
- **During Building:** Click **Open Live Lobby** → copy join code/link for Discord → friends join directly in `eod` with zero manual downloads and AI cars backfill the grid → drop hazards (`Chaos` layer), adjust corners live, hit **Clean Chaos** in 1 click.
- **Publishing (3 Clicks):** **Track Check** passes → **Share Mod** (auto-generates navigation-spline Track Icon + viewport Loading Screen + `.eodmod` Schema 2 with `retail_refs` only) → **Test in Local Game** or **Sign in with GitHub (Device Flow OAuth) & Submit to `eod-mods` Workshop** (maintainer-reviewed PR before going live on public CDN).

## 6. In-App AI Assistant, Subscription Hooking & Sandboxed Importer Spec

### Jobs To Be Done (JTBD)
1. **Live Track Co-Building in Plain English:** *"When I'm editing a track, let me click a toolbar sparkle icon, describe an edit (e.g. 'add a haybale chicane before turn 3' or 'fix Track Check errors'), and watch it apply live with 1-click Undo."*
2. **Zero-Friction Foreign Game Import:** *"When I drop a Wreckfest, Trackmania, Gran Turismo, or NASCAR car/track file onto Creation Kit, let the assistant compile a bespoke Rust or C++ extractor in a sandbox and inject the asset live into my running game and multiplayer lobby."*
3. **Reuse Existing Subscriptions with Zero Setup:** *"Let me hook whichever AI subscription I already pay for (**Antigravity**, **Claude**, or **Codex / ChatGPT**) automatically—with zero API keys, zero manual JSON editing, and zero risk to my other apps."*

### Functional Requirements (`FR-AGENT-01` – `FR-AGENT-07`)
- **`FR-AGENT-01` Auto-Detection & Auth Health Probe:** Auto-detect installed desktop apps (`/Applications/Antigravity.app`, `/Applications/Claude.app`, `/Applications/ChatGPT.app`) and local CLIs (`codex`, `claude`, plus bundled runtimes like `/Applications/ChatGPT.app/Contents/Resources/codex`). Probe subscription auth non-interactively (`codex login status`, `claude --version`) and **actively strip API-key env vars** (`OPENAI_API_KEY`, `CODEX_API_KEY`, `ANTHROPIC_API_KEY`) from child processes so the user's desktop subscription is used cleanly (with an explicit opt-in API-key mode).
- **`FR-AGENT-02` Bounded App-Owned Subprocess Hook (Primary Mechanism):** Rather than requiring manual MCP configuration, `crates/eod-bridge` spawns the selected local CLI/runtime directly as an isolated process group (`shell = false`, new session/process group) with a hard timeout, instant user cancellation (`SIGTERM` → `SIGKILL` on the entire process group), bounded `stdout`/`stderr` byte caps, and typed UI error mapping (`auth_required`, `usage_exhausted`, `provider_busy`, `timeout`, `cancelled`).
- **`FR-AGENT-03` Strict JSON Schema & Atomic Undo Gate:** Every assistant turn passes a strict output JSON schema (`--output-schema` / `--json-schema`) constraining proposed edits to typed `StudioCommand` arrays. `eod-core` validates every command before execution, groups an entire assistant turn into **1 atomic Undo step**, and supports both **Auto-Apply** and **Review & Accept Edits** modes.
- **`FR-AGENT-04` Sandboxed Drop-In Foreign Importer (`work/` + `control/`):** Dropped *Wreckfest*, *Trackmania*, *Gran Turismo*, or *NASCAR* files are staged inside `.eodproj/importers/<job>/` (`work/` for input + generated Rust/C++ extractor compiled via local `cargo`/`clang++`, `control/` for schema, final receipt, and bounded logs). After preview validation, Creation Kit dispatches `asset.hot_inject` live into the running `eod` session and multiplayer lobby.
- **`FR-AGENT-05` Per-Project Chat Continuity:** Store lightweight conversation metadata in `.eodproj/source/agent_history.json` so reopening a track offers *"You have an earlier chat for this track — Continue"*.
- **`FR-AGENT-06` Zero-Mutation Failure Guarantee:** Timed-out, cancelled, crashed, or schema-invalid agent/importer runs never partially mutate `.eodproj`, `scene.json`, or the live simulation.
- **`FR-AGENT-07` Optional 1-Click External MCP & App Handoff (`eod-kit-mcp`):** For users who prefer driving Creation Kit from an external **Antigravity**, **Claude Desktop**, or **Codex** window, `Settings → AI Agents` provides 1-click safe registration (always writing a `.bak` backup first, handling 0-byte `~/.gemini/config/mcp_config.json`, preserving existing keys in `~/Library/Application Support/Claude/claude_desktop_config.json`, and merging `[mcp_servers.eod_creation_kit]` into `~/.codex/config.toml`) over the authenticated local Unix socket (`~/Library/Application Support/EODCreationKit/studio.sock` on macOS; Named Pipe on Windows), plus URL-scheme handoff (`antigravity://`, `claude://`).

### WASM Plugin Fence & Lifecycle Hooks
- **WASM Plugin Fence:** Third-party plugins run in `wasmtime` with **zero** network or arbitrary filesystem access—only the explicitly granted open project capability.
- **Hooks:** Lifecycle hooks (`pre_save`, `post_save`, `pre_cook`, `post_cook`, `on_validate`, `on_publish`). v1.0 ships the host runtime + 1 reference WASM plugin + 1 reference webhook.

## 7. Delivery, Signing, Updates, Workshop Publishing & Actionable Telemetry

### Zero-Prereqs Sealed Distribution & Allowed External Connections
- **Zero End-User Prerequisites:** End users who download the macOS `.dmg`/`.pkg` or Windows MSI/MSIX install **zero prerequisites**—no Python, no Rust, no Homebrew, no Xcode, and no Vulkan SDK. Everything required to run Creation Kit is sealed inside the app bundle. (Homebrew MoltenVK/Vulkan library lookup in `crates/eod-bridge/src/supervisor.rs` is strictly a developer fallback after checking the official `eod.app` bundled libraries.)
- **Only Allowed External Network Connections:** Creation Kit makes **no** undisclosed background network calls. The **only** allowed external network connections are:
  1. The user's chosen AI provider and its web access (when invoked by the user),
  2. Downloading or updating `eod-recomp` from GitHub Releases,
  3. Ed25519-signed Creation Kit auto-updates from GitHub Releases,
  4. Browsing, downloading, and uploading mods on the `eod-mods` Workshop,
  5. Opt-in crash reports and anonymous usage telemetry (only when explicitly enabled by the user).

### GitHub OAuth & Maintainer-Reviewed `eod-mods` Workshop Uploads
- **Zero Sign-In for Browsing & Multiplayer:** Browsing the `eod-mods` Workshop, downloading mods, and live multiplayer auto-syncing require **no sign-in**.
- **GitHub Device Flow OAuth for Uploads:** Uploading or publishing a `.eodmod` to the `eod-mods` Workshop requires **GitHub Device Flow OAuth** (**"Sign in with GitHub"** inside Creation Kit—never storing user passwords).
- **3-Tier Creator Identity & Self-Promotion:** New projects auto-fill creator metadata in priority order: (1) signed-in GitHub OAuth profile (`author`, `@handle`, profile URL) when signed in, (2) the signed-in OS user's full name (`NSFullUserName()` on macOS) when not signed in, and (3) manual per-project override anytime in New Project / Mod Settings. Author/GitHub promo fields live strictly in `.eodproj` / `.eodmod` metadata and are never sent in crash reports or telemetry.
- **Pre-Upload Gate & Maintainer Review:** Publishing runs **Track Check**, verifies all SHA-256 hashes, verifies **zero copyrighted retail disc assets** are bundled (`retail_refs` only), and submits the `.eodmod` under the creator's GitHub account as a **maintainer-reviewed submission / Pull Request** on `eod-mods`. Nothing goes live on the public CDN until the maintainer inspects and approves/merges it.

### Packaging, Signing & Auto-Updater
- **macOS (First):** Sealed `EOD Creation Kit.app` (`EOD Creation Kit` + `eod-kit-mcp` + `eod-crash-reporter`) distributed via `.dmg` and `.pkg`. Fast unsigned builds for local dev/agent testing; GitHub Actions release pipeline handles Apple Developer signing/notarization (with documented ad-hoc fallback for early previews). All user data stays in `~/Library/Application Support/EODCreationKit/` with an in-app **Uninstall / Clean Reset** tool.
- **Windows (Second):** Signed MSI/MSIX installer with `.eodproj`/`.eodmod` associations and clean uninstaller asking before deleting user projects.
- **Auto-Updater:** Zero-cost GitHub Releases JSON manifest verified by an **Ed25519 public key** baked into the app (private signing key stored strictly in GitHub Actions Secrets), `Stable`/`Beta` channels, background download, atomic swap, and **10-second startup crash rollback**.

### Actionable Telemetry & Crash Reporting (Zero-Cost Supabase Free Tier)
Mirrors `eod-recomp`'s storage circuit breakers, daily-salted IP-hash rate limits, RLS, and `k >= 3` k-anonymity enforcement in two dedicated tables:
- **`studio_crashes` (Out-of-process `crash-handler` + `minidumper`):** OS version, GPU/wgpu adapter, Creation Kit + `eod` versions, Rust panic backtrace or native minidump stack trace, and a ring buffer of the **last 25 `StudioCommand` names** (zero file paths, zero project names, zero PII), with a **"View payload before sending"** button.
- **`studio_stats` (Opt-in daily rollups):** Onboarding completion rate, time-to-first-`F4`-drive, Live Forge lobby session counts & player counts, mode/tool usage counts, top Track Check failure codes, `p50`/`p99` cook and Live Link delta latency, and MCP/agent invocation counts.

## 8. v1.0 Pass/Fail Exit Criteria

- **Cold Launch & Performance:** Boots in `<1s`; live shared GPU viewport runs `>=60 FPS` on Apple Silicon; incremental road/collider delta patches apply in `<150ms` (`<2ms` local BVH patch for dropped static sheds).
- **Complete EOD Asset & Template Coverage:** 100% of retail EOD tracks load as editable templates and 100% of retail EOD assets are indexed with thumbnails and auto-collision in pure Rust.
- **Live Chaos & Director-vs-Driver Proof:** End-to-end test verifies dragging/dropping a haybale onto a moving AI car, batch-spawning 3,000 physics props, dropping a shed in front of an AI car, dragging a road node mid-race with live AI re-routing, broadcasting deltas to an online `eod` driver with zero reload, 1-click **Clean Chaos**, and 1-step Undo.
- **Headless Agent Parity:** `eod-cli` and `eod-kit-mcp` run Blank Track → Road → Props → Track Check → `.eodmod` Export with zero GUI.
- **Harness Compliance:** `cargo xtask harness-check` passes with **zero `.py` files in the repo outside `apps/blender-addon/`**, zero root clutter, zero `.rs`/`.swift` files over 450 LOC, zero illegal crate edges, and 100% `PARITY_LEDGER.toml` + WF2 media-frame traceability.
