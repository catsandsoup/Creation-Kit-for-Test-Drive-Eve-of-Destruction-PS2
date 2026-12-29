# Apple HIG, MacBook Gestures, Motion & SwiftUI Guidelines for macOS

**Scope:** Authoritative macOS UI/UX reference for `apps/macos-swiftui` in EOD Creation Kit.  
**Rule of Combination ("WF2 Brain, Apple Pro-App Body"):**
- Mirror Wreckfest 2 1:1 for **workflow, panel structure, fields, and hotkeys ONLY**—do **NOT** copy WF2's boxy Windows styling, flat grey frames, or thick orange card borders.
- Style every SwiftUI view like Apple's **Reality Composer Pro / Final Cut Pro** using SwiftUI 6: `NavigationSplitView` + native `.inspector()`, translucent materials over an edge-to-edge viewport, floating translucent viewport HUD pills, `.formStyle(.grouped)`, continuous squircle cards, SF Pro with `.monospacedDigit()` on all numeric readouts, restrained `.tint(.orange)` accents, and `.snappy`/`.smooth` spring animations.

---

## 1. Apple Human Interface Guidelines (HIG) for macOS

### Window Architecture & Chrome
- **Unified Titlebar & Toolbar:** Use macOS unified titlebar + toolbar (`.windowToolbarStyle(.unified)` or `.unifiedCompact`) so the 5 Track-Edit Mode switcher, Play/Test (`F4`), Track Check, and Live Lobby status live cleanly in the window toolbar without wasting vertical canvas space.
- **Multi-Pane Pro App Layout:** Follow Apple's pro-creative app structure (Final Cut Pro / Xcode / Logic Pro):
  - Resizable split views with persistent column widths and collapsible sidebars/inspectors (`Cmd+Option+S` / `Cmd+Option+I`).
  - Support native full-screen, Split View, Stage Manager, and multi-monitor dragging cleanly.
  - Respect minimum window size and never clip toolbar controls or inspector fields when resized.
- **Dark Mode, Vibrancy & Materials:**
  - Default to macOS Dark appearance for the 3D editor workspace (matching WF2's dark IDE), using semantic system materials (`.ultraThinMaterial`, `.regularMaterial`, `NSVisualEffectView` sidebar/header vibrancy) and semantic colors (`Color.primary`, `Color.secondary`, `Color.accentColor`, `NSColor.windowBackgroundColor`, `NSColor.controlBackgroundColor`) rather than hardcoded RGB values everywhere.
  - Ensure >= 4.5:1 contrast for body text and >= 3:1 for icons/active borders.
- **Typography & Density:**
  - Use San Francisco (`Font.system(...)`) with macOS semantic text styles (`.headline`, `.subheadline`, `.body`, `.callout`, `.caption`, `.caption2`).
  - Use **monospaced digits** (`.monospacedDigit()`) for all live numeric readouts (3D coordinates, rotation angles, scale, FPS, frame latency, brush radius/density, distances) so numbers never jitter horizontally during drags.
  - Use `.controlSize(.small)` or `.regular` consistently in dense inspector panels so sliders, scrubbers, and checkboxes align on a clean 4pt/8pt grid.
- **Menu Bar & Keyboard Shortcuts:**
  - Every primary action must appear in the macOS menu bar (`File`, `Edit`, `View`, `Track`, `Window`, `Help`) with standard Apple shortcuts:
    - `Cmd+N` New Project, `Cmd+O` Open, `Cmd+S` Save, `Cmd+Shift+S` Save All / Duplicate, `Cmd+Z` Undo, `Cmd+Shift+Z` Redo, `Cmd+X/C/V` Cut/Copy/Paste, `Cmd+D` Duplicate, `Cmd+,` Settings, `Cmd+Q` Quit.
  - Keep WF2 3D viewport hotkeys (`RMB+WASD`, `Q/W/E/R`, `X`, `K`, `G`/`Alt+G`, `H`, `F4`, `Shift+Wheel`, `Ctrl+Wheel`) active whenever the 3D Scene View has focus, without conflicting with macOS system shortcuts.
- **Dialogs, Sheets & Non-Blocking Feedback:**
  - Use window-attached **sheets** (`.sheet`) for Project Settings, Track Settings, and Export/Share Mod dialogs rather than floating modal alerts.
  - Use standard `NSSavePanel` / `NSOpenPanel` (or `.fileImporter` / `.fileExporter`) for OS file picking—never build custom file-system browsers.
  - Use non-blocking inline banners/toasts for recoverable warnings (e.g., >250k tri `.obj` auto-decimation offer, invalid road spline warning, live `eod` crash relaunch banner).
  - Reserve native alerts (`.alert`) for destructive confirmations (e.g., unsaved changes on close, Clean Reset/Uninstall).

---

## 2. MacBook & macOS Trackpad, Mouse & Input Gestures

Modern Mac users alternate between a **MacBook built-in Force Touch trackpad**, **Magic Trackpad**, and a **3-button scroll mouse**. Every 3D viewport and panel interaction must feel effortless on both without breaking WF2 mouse+keyboard muscle memory.

### Standard macOS System & Panel Gestures
- **Primary Click / Tap:** Select item, activate control, place/click node.
- **Double-Click:** Focus/frame entity in Scene View, open project card on Start Screen, rename inline where supported.
- **Secondary Click (Two-Finger Tap / Right-Click / `Control+Click`):** Open native `.contextMenu` on Scene Hierarchy items, Asset Library cards, Decal/Foliage entries, and viewport entities.
- **Two-Finger Scroll (Trackpad) / Scroll Wheel:** Natural-direction inertial scrolling in lists, asset grids, and inspectors; respects the user's macOS *Natural Scrolling* preference automatically.
- **Hover (`.onHover`):** Show subtle highlight states, hover tooltips (`.help(...)` with shortcut hints), and cursor feedback (`NSCursor.openHand`, `closedHand`, `resizeLeftRight`, `crosshair`).

### MacBook Trackpad Ergonomics in the 3D Scene View
- **Pinch (`MagnifyGesture` / `NSEvent.magnify`):** Smooth camera dolly / zoom toward cursor in the 3D viewport (maps alongside scroll-wheel zoom).
- **Two-Finger Pan (`scrollWheel` with `hasPreciseScrollingDeltas`):** Smooth orbital pan/dolly on MacBook trackpads; `Option + Two-Finger Drag` orbits around selection pivot; `Shift + Two-Finger Drag` pans camera plane—giving MacBook users full 3D navigation even without an external mouse, while keeping `RMB + WASD` intact for mouse users.
- **Two-Finger Rotate (`RotateGesture` / `NSEvent.rotate`):** Optional smooth yaw/roll adjustment or object rotation when a gizmo rotate handle is active.
- **Smart Zoom (Two-Finger Double-Tap):** Frame selected object / reset zoom on the current viewport target.
- **Force Touch / Haptic Feedback (`NSHapticFeedbackManager`):** Trigger subtle `.alignment` haptic feedback on MacBook trackpads when an entity snaps to grid, aligns to a Forge piece socket, or hits a 0°/90° rotation detent.
- **Brush Size & Density on Trackpad:** Support `Shift + Two-Finger Scroll` (brush size) and `Ctrl + Two-Finger Scroll` (density) in Terrain Paint and Foliage Paint modes, matching WF2's `Shift+Wheel` and `Ctrl+Wheel`.

---

## 3. UI Animations & Motion Guidelines (macOS)

Apple HIG emphasizes **purposeful, lightweight, interruptible motion** that clarifies spatial relationships without ever slowing down pro workflows:

- **Interruptible Spring Physics:** Prefer SwiftUI spring curves (`.spring(response: 0.25, dampingFraction: 0.85)` or `.snappy(duration: 0.2)`) over rigid linear eases for panel disclosures, mode pills, inspector reveals, and toast banners so rapid user clicks reverse smoothly mid-flight.
- **Fast Pro-Tool Pacing (120 Hz ProMotion Ready):**
  - Micro-interactions (hover, selection pill, button press): `0.10s–0.18s`.
  - Panel/sidebar/inspector show-hide and mode switches: `0.18s–0.28s`.
  - Never animate 60–120 Hz real-time 3D viewport drags, gizmo transforms, or brush strokes through SwiftUI layout animations (keep those direct in `eod-viewport` / `wgpu` for zero latency).
- **Spatial Continuity:** Use `.matchedGeometryEffect` sparingly for the active 5-Mode segmented pill or Track Check status badge so the eye tracks state transitions cleanly.
- **Dirty Indicator & Status Feedback:** Use subtle opacity/scale transitions when the orange `*` unsaved indicator appears/clears on Save (`Cmd+S`), or when a live multiplayer driver ping pulses.
- **Strict Reduce Motion Compliance:** Always check `@Environment(\.accessibilityReduceMotion)`:
  - When enabled, replace sliding/scaling transitions with instant state changes or subtle cross-fades (`.opacity`), and disable non-essential pulsing animations.

---

## 4. SwiftUI Guidelines & Requirements for macOS UI Design

### Architecture & State Boundaries (EOD Creation Kit Rules)
- **Thin Shell Over `eod-ffi`:** `apps/macos-swiftui` calls **only** `eod-ffi` (UniFFI). Never read `.eodproj`, `.eodmap`, `.eodmod`, or open sockets directly from Swift.
- **Modern Observation (`@Observable`):** Target macOS 14+ (Sonoma / Sequoia) using Swift's `@Observable` view models wrapping immutable Rust snapshots—avoiding unnecessary view tree invalidation.
- **Strict Main-Actor Discipline:** Keep all SwiftUI state updates on `@MainActor`; dispatch `eod-ffi` commands and heavy queries off the main thread so the UI never drops below 60–120 FPS.

### Required macOS SwiftUI Patterns
- **Scene & Windowing:**
  - `WindowGroup` for the main Creation Kit studio window (with `.defaultSize(width: 1440, height: 900)` and `.windowToolbarStyle(.unified)`).
  - `Settings` scene (`Cmd+,`) for app preferences (`eod` binary path, retail disc folder, telemetry opt-in, local LLM agent hooks, auto-update channel).
  - `.commands { ... }` with `CommandGroup` and `CommandMenu` using `@FocusedValue` / `@FocusedBinding` so menu bar actions target the active window cleanly.
- **5-Region Layout Mapping:**
  - Use `NavigationSplitView` / `HSplitView` + `.inspector(isPresented:)` for the WF2 5-region dark IDE (Top Toolbar/Mode Bar, Left Scene Hierarchy / Mode Tool Panel, Center Live 3D Viewport, Right Inspector, Bottom Asset Library / Track Check Drawer).
- **Mandatory Virtualization for Large Lists:**
  - Always filter and sort the Universal EOD Asset Library, Scene Hierarchy, and Track Check diagnostics **in Rust** (`eod-core` / `eod-formats`).
  - Render large collections in SwiftUI exclusively with virtualized containers: `List`, `Table`, and `LazyVGrid` (inside `ScrollView`) with stable `Identifiable` IDs—never `ForEach` inside an eager `VStack` for hundreds/thousands of assets or scene nodes.
- **Zero-Copy 3D Viewport Hosting (`NSViewRepresentable`):**
  - Host the shared `IOSurface` Metal + `wgpu` overlay inside a dedicated `NSViewRepresentable` backed by a `CAMetalLayer`.
  - Forward keyboard (`keyDown`/`keyUp`), mouse (`mouseDown`/`rightMouseDragged`/`scrollWheel`), and trackpad (`magnifyWithEvent`/`rotateWithEvent`) events cleanly to `eod-viewport` / `eod-ffi` while cooperating with SwiftUI focus (`@FocusState`).
- **Accessibility & VoiceOver:**
  - Provide `.accessibilityLabel`, `.accessibilityHint`, and `.help("Tooltip (Shortcut)")` on every icon-only toolbar button and gizmo toggle.
  - Support Full Keyboard Access (`Tab` / `Shift+Tab` focus ring) across all forms, inspectors, and dialogs.
- **Zero Potemkin UI & Clean Vocabulary:**
  - Never render unimplemented tabs, placeholder buttons, or stub menu items.
  - Every top-level SwiftUI panel/mode must carry `/// ledger: <ID>` referencing `reference/PARITY_LEDGER.toml` and pass `cargo xtask harness-check` (including the 450-LOC file cap and banned UI vocabulary lint).

---

## 5. In-App AI Assistant UX & SwiftUI 6 Interaction Model (`PLAT-AGENT-01`)

Follows Apple's native pro-app assistant ergonomics (Xcode 27 quick-prompt popover + collapsible PowerPoint/Xcode side drawer) without adding permanent chrome or stealing 3D viewport area:

### Entry Point & Progressive Disclosure
- **Unified Toolbar Trigger:** Place a single restrained sparkle/chat icon button in the top-right unified toolbar (`.toolbar`, shortcut `Cmd+Shift+A`, `.help("Ask AI Assistant (Cmd+Shift+A)")`). Zero permanent assistant chrome is visible until invoked.
- **Mode A — Quick-Prompt Popover (Xcode 27 Style):**
  - Clicking the toolbar icon opens a compact translucent `.popover` (`RoundedRectangle(cornerRadius: 14, style: .continuous)` + `.ultraThinMaterial`) anchored directly beneath the icon.
  - Contains: single focused prompt composer (`"Ask Antigravity, Claude, or Codex..."`), paperclip button / drag-and-drop dropzone for foreign car/track files, compact provider & reasoning pill (`Antigravity` | `Claude` | `Codex (ChatGPT)`), expand-to-sidebar button, and send arrow (`Cmd+Return`). Pressing `Esc` dismisses cleanly.
- **Mode B — Docked Collapsible Assistant Pane (PowerPoint / Xcode Style):**
  - Expanding from the popover (or opening from a dropped importer file) docks a translucent right-side SwiftUI pane (or switches the inspector tab cleanly) with:
    - Context-aware starter action chips (e.g., `"Place haybale chicane"`, `"Import dropped car/track"`, `"Run Track Check & fix"`).
    - Per-project continuity banner (`"You have an earlier chat for this track — Continue"`).
    - Live streaming step/progress pills (e.g., `Staging file` → `Compiling Rust extractor` → `Injecting live into eod`) with a working **Stop / Cancel** button.
    - Bottom composer bar with provider pill (`Antigravity` | `Claude` | `Codex (ChatGPT)`), **Accept All Edits / Review** toggle, and 1-click **Undo Turn** button.

### Swift 6 Concurrency, Motion & Accessibility
- **Zero Main-Thread Blocking:** All subprocess health probes, agent invocations, and importer compiles run off `@MainActor` inside a Swift 6 `actor` calling `eod-ffi`; UI state updates stream cleanly onto `@MainActor` via `AsyncStream`.
- **Motion & Typography:** Use `.snappy(duration: 0.22)` / `.smooth` spring animations for popover/drawer reveal and status chip transitions, falling back to instant cross-fade when `@Environment(\.accessibilityReduceMotion)` is enabled. Apply `.monospacedDigit()` to all elapsed-time, entity-count, and token readouts.
- **Keyboard & VoiceOver:** Every icon-only button (sparkle trigger, paperclip attach, provider pill, cancel, send, undo) must carry `.accessibilityLabel`, `.accessibilityHint`, and full keyboard focus support.
