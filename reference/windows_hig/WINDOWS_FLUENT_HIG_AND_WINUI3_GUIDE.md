# Windows 11 Fluent Design Guidelines, Input, Motion & WinUI 3 Reference

**Scope:** Authoritative Windows UI/UX reference for `apps/windows-winui3` in EOD Creation Kit, paired with the official Microsoft `winui` agent plugin (`winui-design`, `winui-dev-workflow`, `winui-code-review`, `winui-ui-testing`, `winui-packaging`, and `windows-lob-xaml`).  
**Rule of Combination ("WF2 Brain, Windows 11 Fluent Pro-App Body"):**
- Mirror Wreckfest 2 (`reference/wf2_modding/`) 1:1 for **workflow, 5-region panel structure, fields, direct-on-viewport tools, and hotkeys ONLY**—do **NOT** copy WF2's boxy legacy styling, flat grey rectangles, or thick orange card borders.
- Style every WinUI 3 surface as a first-class Windows 11 Fluent creative studio (Clipchamp / Visual Studio / WinUI 3 Gallery): `MicaBackdrop` base layer for window chrome and commanding, elevated `LayerFillColorDefaultBrush` / `CardBackgroundFillColorDefaultBrush` content surfaces, `AcrylicBackgroundFillColorDefaultBrush` transient flyouts/popovers, `Segoe UI Variable` type ramp with tabular numeric alignment (`Cascadia Mono` / tabular numerals on live coordinates and FPS), `Segoe Fluent Icons` via `{ThemeResource SymbolThemeFontFamily}`, restrained warm-amber `#F58220` studio accent tokens with full `Light` / `Dark` / `HighContrast` support, and fast Windows 11 cubic-bezier motion respecting `UISettings.AnimationsEnabled`.

---

## 1. Windows 11 Fluent Design System Foundations

### Window Architecture, Materials & Elevation
- **Two-Layer Fluent Hierarchy (`Elevation` & `Materials`):**
  - **Base Layer (`MicaBackdrop`):** Apply `SystemBackdrop = new MicaBackdrop()` on `MainWindow`. Use the base layer for the integrated title bar, `MenuBar` (`File`, `Edit`, `Live`, `View`), top command toolbar, and structural navigation rail. Mica automatically reflects window active/inactive focus states.
  - **Content Layer (`Layer` / `Card`):** Elevate inspector groups, project/template cards, and Scene Hierarchy / Asset Library containers using `{ThemeResource LayerFillColorDefaultBrush}`, `{ThemeResource CardBackgroundFillColorDefaultBrush}`, and 1px `{ThemeResource CardStrokeColorDefaultBrush}` / `{ThemeResource DividerStrokeColorDefaultBrush}` strokes.
  - **Transient Surfaces (`Acrylic` & `Smoke`):** Use `{ThemeResource AcrylicBackgroundFillColorDefaultBrush}` with `{ThemeResource SurfaceStrokeColorFlyoutBrush}` on `Flyout` / `MenuFlyout` popovers (Director Lobby, AI Quick-Prompt, Snapping settings), and `ContentDialog` Smoke dimming for modal decisions (New Project, Move to Trash confirmation, Settings & Privacy).
  - **Canonical Windows 11 Elevation Ramp:** Window/Dialog = `128`, Flyout = `32`, Tooltip = `16`, Card = `8`, Control = `2` (Pressed = `1`), Layer = `1`. Never alter `BackgroundSizing` from `InnerBorderEdge` on bordered Acrylic surfaces.
- **Explicit DPI-Aware Window Sizing:**
  - WinUI 3 has no `SizeToContent`. Size `MainWindow` explicitly in its constructor to `1380 × 860` DIPs scaled by `GetDpiForWindow(hwnd) / 96.0` via `AppWindow.Resize(SizeInt32)`. Never set fixed `Width`/`Height` on the root `Grid`.

### Color, Semantic Brushes & Contrast Themes
- **Dark-Default Studio Chrome with Full Theme Support:**
  - Default the 3D studio root to `ElementTheme.Dark` (matching WF2's dark creative viewport) while referencing `{ThemeResource ...Brush}` everywhere (`TextFillColorPrimaryBrush`, `TextFillColorSecondaryBrush`, `ControlFillColorDefaultBrush`, `SubtleFillColorSecondaryBrush`, `CardBackgroundFillColorDefaultBrush`, `CardStrokeColorDefaultBrush`, `SystemFillColorSuccessBrush`, `SystemFillColorCautionBrush`, `SystemFillColorCriticalBrush`).
  - Define custom `ThemeDictionaries` explicitly for `Light`, `Dark`, and `HighContrast` (never `Default`). Inside `HighContrast`, use only `SystemColor*Brush` tokens with zero opacity overrides and never set `HighContrastAdjustment="None"`.
  - Never communicate Track Check severity, dirty state, or lobby sync status by color alone—always pair color with a `Segoe Fluent Icons` glyph (`CheckMark`, `Warning`, `ErrorBadge`) and concise text.

### Typography, Writing Style & Geometry
- **Segoe UI Variable Type Ramp (Effective Pixels):**
  - `CaptionTextBlockStyle` (`12/16 epx` Regular) — helper hints, metadata counts, status badges.
  - `BodyTextBlockStyle` (`14/20 epx` Regular) — standard controls, inspector labels, chat messages.
  - `BodyStrongTextBlockStyle` (`14/20 epx` Semibold) — card titles, group headers, selected rows (use Semibold `600`, never Bold/Italic, per Windows 11 type ramp).
  - `SubtitleTextBlockStyle` (`20/28 epx` Semibold) — dialog/section headers.
  - `TitleTextBlockStyle` (`28/36 epx` Semibold) — Start Screen hero title.
  - **Tabular Numerals:** Format all live 3D coordinates, angles, scales, brush radii, FPS, ping ms, and match counters with tabular monospaced digits so numbers never jitter horizontally during 60–120 Hz drags.
- **Fluent Geometry & 4px Grid:**
  - Use `{ThemeResource ControlCornerRadius}` (`4px`) for buttons, inputs, sliders, and list backplates; `{ThemeResource OverlayCornerRadius}` (`8px`) for flyouts, floating HUD pills, and dialogs; `0px` where adjacent split panes meet.
  - Align all margins, paddings, and stack spacings to `4px` multiples (`4, 8, 12, 16, 20, 24`).
- **Windows Writing Style:**
  - Sentence casing for labels, headings, menu items, and buttons; active-voice concise verbs on buttons with no trailing periods; periods on full-sentence tooltips, `InfoBar` messages, and `ContentDialog` descriptions.

---

## 2. Mouse, Precision Touchpad, Wheel & Keyboard Input on Windows

Windows creators alternate between a **3-button scroll mouse** and a **Windows Precision Touchpad**. Preserve 100% of Wreckfest 2's mouse+keyboard muscle memory while supporting Precision Touchpad gestures cleanly:

- **Primary Left-Click / Drag:** Select object or spline point (`< 3 px` jitter guard), drag gizmo handle (`Ctrl` snaps along ground, `Alt` aligns to surface normal / inserts spline point), or paint continuous terrain/foliage strokes (with 40 ms hold repeat for brushes and 400 ms hold keepalive for held live cars).
- **Right-Mouse + `WASD` / `Q` / `E` (+ `Shift` 3× Boost):** Immediate 60 Hz freecam look + flight in Scene View (`RMB + Wheel` adjusts fly speed `1..400 m/s`); clicking `RMB` without looking finishes an active spline/route/decal line, matching WF2.
- **Middle-Mouse Drag / `Shift + Wheel/Pan`:** World-units-per-pixel camera plane pan scaled to current orbit-pivot depth.
- **`Alt + Wheel/Touchpad Pan`:** Smooth pivot-locked orbit around the selected entity (when visible ahead) or the last raycast center-of-view point, with zero first-frame jump.
- **Scroll Wheel & Brush Shortcuts:** Proportional dolly zoom by default; `Shift + Wheel` resizes Terrain/Foliage brush (`0.5..80 m`); `Ctrl + Wheel` adjusts Foliage density (`0.1..20`). Ignore touchpad inertia coasting frames so camera movement stops cleanly when fingers lift.
- **Focus-Scoped Hotkeys (`Zero Key Theft from TextBoxes`):**
  - Windows menu accelerators: `Ctrl+N` New Blank Project, `Ctrl+Shift+N` New From Template, `Ctrl+S` Save Mode, `Ctrl+Shift+S` Save All, `Ctrl+Z` Undo, `Ctrl+Y` / `Ctrl+Shift+Z` Redo, `Ctrl+X/C/V` Cut/Copy/Paste, `Ctrl+D` Duplicate, `Ctrl+A` Select All, `Ctrl+Alt+I` Toggle Inspector.
  - Viewport single-key shortcuts (`Q` Select, `W` Move, `E` Rotate, `R` Scale, `Shift+R` Skew, `M` Ruler, `X` World/Local, `K` Snapping, `G` / `Alt+G` Drop to Ground, `F` Frame Selected, `H` Hide/Show, `Delete`/`Back` Delete point or entity, `Enter` Finish line, `Esc` Cancel drag / End line / Deselect, `F4` Instant Scene View <-> Game View toggle) fire from the viewport and Scene Hierarchy **only** when focus is not inside a `TextBox` / `NumberBox` / `AutoSuggestBox` and no modal `ContentDialog` is open.

---

## 3. Motion & Animation Guidelines (Windows 11)

- **Fast, Direct Windows 11 Timing:**
  - Rely on built-in WinUI 3 control micro-interactions, `EntranceNavigationTransitionInfo`, and subtle `83–167 ms` opacity/offset transitions (`cubic-bezier(0, 0, 0, 1)` direct entrance, `cubic-bezier(0.55, 0.55, 0, 1)` point-to-point).
  - Never route 60–120 Hz viewport camera motion, 3D gizmo line projection, or brush strokes through XAML storyboard animations.
- **Accessibility Animation Toggle (`UISettings.AnimationsEnabled`):**
  - Query `Windows.UI.ViewManagement.UISettings().AnimationsEnabled` and suppress non-essential panel/scroll transitions when the user has turned off *Animation effects* in Windows Settings → Accessibility → Visual effects.

---

## 4. WinUI 3 & C# Architecture Guardrails (`winui` Plugin)

- **Thin Shell Over `eod-ffi` (`eod_ffi.dll`):** `apps/windows-winui3` communicates with the Rust core exclusively through P/Invoke (`Bridge/NativeMethods.cs` → `eod_ffi.dll`). Zero business logic, file parsing, or socket protocols live in C#.
- **Zero UI-Thread Blocking:** Execute all `eod_ffi` calls, thumbnail loads, and `EODF` shared-memory frame reads off the UI thread (`Task.Run` / dedicated serial worker queues) and marshal observable property updates onto `DispatcherQueue`. Never call `.Result`, `.Wait()`, or `.GetAwaiter().GetResult()` on the UI thread.
- **Compiled `{x:Bind}` & Virtualization:**
  - Prefer compiled `{x:Bind}` with explicit `Mode=OneWay` / `Mode=TwoWay` (`UpdateSourceTrigger=PropertyChanged` on `TextBox.Text`), `x:DataType` on `DataTemplate`s (never on `Page`/`Window`), and static helper methods instead of `Converter={x:Null}`.
  - Render the Universal EOD Asset Library (`GridView`), Scene Hierarchy (`ListView`), and chat/diagnostic collections via virtualized WinUI 3 controls backed by Rust-side filtering—never inside an unconstrained `ScrollViewer` wrapping an eager `StackPanel`.
- **Accessibility (`UI Automation`):**
  - Provide unique `AutomationProperties.AutomationId` on every interactive control and `AutomationProperties.Name` + `ToolTipService.ToolTip` (with keyboard shortcut hint) on every icon-only button.
- **450-LOC Cap & Ledger Traceability:**
  - Every `.cs` and `.xaml` file in `apps/windows-winui3/` must stay `<= 450` non-blank lines, avoid banned UI jargon, and carry `/// ledger: <ID>` on top-level views/models matching `reference/PARITY_LEDGER.toml`.

---

## 5. In-App AI Assistant & Director Lobby UX on Windows (`PLAT-AGENT-01`, `EOD-LIVE-MP-01`)

- **Toolbar Entry Points:** Single restrained toolbar buttons with `Flyout` popovers for **Director Lobby** (garage code, copy invite link to `Windows.ApplicationModel.DataTransfer.Clipboard`, live player sync notes, Permanent/Chaos selector, Clean Chaos) and **AI Assistant** (`AIQuickPromptPopover` with immediate expand to the right-docked `320 epx` `AIAssistantSidePane`).
- **AI Assistant Docked Side Pane:** Supports drag-and-drop (`AllowDrop="True"`, `DragOver`/`Drop` `StorageItems`) and `FileOpenPicker` (`WinRT.Interop.InitializeWithWindow`) for foreign car/track files, `Claude` / `Codex` provider selector, 1-click MCP registration (`%APPDATA%\Claude\claude_desktop_config.json`, `%USERPROFILE%\.codex\config.toml`, `%USERPROFILE%\.gemini\config\mcp_config.json`), streaming action chips, **Stop**, and 1-click **Undo These Changes**.
