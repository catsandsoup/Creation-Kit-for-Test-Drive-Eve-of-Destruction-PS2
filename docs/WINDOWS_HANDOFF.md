# Windows handoff: WinUI 3 app (v0.8 work in progress)

Written on macOS (Apple M2 Pro). The Mac has no .NET SDK or Windows SDK, so **none of the C# has ever been compiled**. Treat it as unbuilt source.

## State at handoff

### Done and verified on macOS
- Rust core works for Windows x64:
  - `eod-ffi` builds as `cdylib` (`eod_ffi.dll`).
  - Retail/install path detection, projects dir, input socket, and the agent socket (loopback TCP plus token on Windows) are covered.
  - Process-tree stop uses `taskkill`.
  - Tests are cross-platform.
- `cargo xtask harness-check` is green. `cargo test` on eod-bridge, eod-plugin-api, eod-ffi, eod-core and eod-formats is green.
- `cargo xtask bundle-windows` exists. It builds the DLL and `eod-kit-mcp.exe`, then runs `dotnet publish`. It has **not been run**.
- Windows HIG reference: `reference/windows_hig/WINDOWS_FLUENT_HIG_AND_WINUI3_GUIDE.md`. `windows-winui3` was added to `reference/PARITY_LEDGER.toml`.

### Written but never compiled (`apps/windows-winui3/EODCreationKit/`)
- Project files: `EODCreationKit.csproj`, `app.manifest`, `Package.appxmanifest`, `Program.cs` (`--qa-smoke`), `App.xaml`, `MainWindow.xaml(.cs)`.
- `Bridge/`: 11 files, 1:1 with Swift `Bridge/`.
- `State/`: 9 files, 1:1 with Swift `State/`.
- Views:
  - `ViewportInputController`
  - `SettingsConsentView`
  - `NewProjectDialog`
  - `StartScreenView`
  - `AssetLibraryView`
  - `SceneHierarchyView`
  - `EntityInspectorView`
  - `ToolControls`
  - `TerrainPaintPanelView`
  - `DecalsAndFoliagePanels`
  - `NavigationPanelView`
  - `SplinePanelView`

### NOT done: the build will fail until these exist
`MainWindow.xaml.cs` references `TrackEditorView`, which does not exist. Write these in `Views/`, mirroring the Swift files in `apps/macos-swiftui/Sources/EODCreationKit/Views/`:

| New C# file | Swift source | Notes |
|---|---|---|
| `ViewportTabBar.cs` | `ViewportTabBar.swift` | Game/Scene toggle, play/pause, FPS status |
| `SceneViewToolbarPill.cs` | `SceneViewToolbarPill.swift` | tools, World/Local, snapping flyout, drop to ground, display/projection |
| `LiveViewportView.cs` | `LiveMetalViewportView.swift` | Read the EODF frame file (magic `0x46444F45`, 32-byte header: width@12, height@16, stride@20, seq@24, RGBA). Draw it into a `WriteableBitmap` (BGRA). Draw the lockstep overlay lines from `Model.BuildLockstepOverlay`. Forward pointer, wheel and key events to `ViewportInputController`. Call `StepTick` at about 60 Hz. |
| `ViewportOverlayView.cs` | `ViewportOverlayView.swift` | HUD pills, projected labels, crash banner, offline card, hint pill |
| `LobbyPopoverView.cs` | `LobbyPopoverView.swift` | Director Lobby flyout |
| `AIAssistantView.cs` | `AIAssistantView.swift` | Quick prompt and 320-wide side pane. Use a `FileOpenPicker` with `InitializeWithWindow`. |
| `TrackEditorView.xaml(.cs)` | `TrackEditorView.swift` | Composes everything. It must expose `InputController` and `RefreshFromScene()` (both used by `MainWindow`). It must also call `StartLivePolling`, `StartAssistant` and `ConnectOrLaunchLiveEodAsync` on load. |

Also still to do:
- Create `Assets/StoreLogo.png`, `Square44x44Logo.png`, `Square150x150Logo.png` and `Wide310x150Logo.png`. `Package.appxmanifest` references them.
- Create the xUnit project `Tests/EODCreationKit.Tests/`. Mirror the four Swift test files in `apps/macos-swiftui/Tests/`: AssistantPanel, LobbyPanel, Panel and ViewportInput. Include the negative tests. Compile `Bridge/`, `State/` and `ViewportInputController.cs` into it, and copy `eod_ffi.dll` next to the tests.
- Write `.github/workflows/release.yml`. It needs a Windows x64 job (harness-check, cargo test, `cargo xtask bundle-windows`, `dotnet test`, stripped-env `EODCreationKit.exe --qa-smoke`, zip) and a macOS arm64 job (the existing `bundle-macos` and dmg). A final job publishes the release.
- Check `Views/*.xaml.cs` against the generated XAML for name mismatches.

## Windows setup
1. Install Rust stable (MSVC), the .NET 8 SDK, Visual Studio Build Tools with the "Desktop development with C++" workload, Windows SDK 10.0.19041 or newer, and Developer Mode.
2. Install WinApp CLI 0.7+ (`winget install Microsoft.WinAppCli`). This repo's agent rules default Windows work to the `winui` plugin skills (`winui-design`, `winui-dev-workflow`, `winui-code-review`).
3. Run `cargo xtask harness-check` and `cargo build --release -p eod-ffi -p eod-kit-mcp`.
4. Run `dotnet build apps/windows-winui3/EODCreationKit/EODCreationKit.csproj -c Release -p:Platform=x64`. Fix compiler and XAML errors first. Expect some.

## Rules to keep (enforced by `harness-check`)
- Every `.rs`, `.swift`, `.cs` and `.xaml` file has at most 450 non-blank lines.
- Never put these strings in a UI string literal: `GameObject`, `MonoBehaviour`, `Blueprint`, `GS `, `VU1`, `VRAM`, `EE `, `PS2`, `SLUS_`.
- No `.py` files anywhere. No `.sh`, `.bat` or `.command` files under `crates/` or `apps/`.
- Only the allowed root files and folders (see `xtask/src/harness_check.rs`).
- Never use `AnyCPU` (x64 or ARM64 only). Never call `ApplicationData.Current` unpackaged. Settings already live in `%APPDATA%\EODCreationKit`.
- Label GUI feel as "Awaiting Human Visual/Feel Sign-Off" until a person has looked at it.

## Release (v0.8.0)
Not tagged or released yet. Once Windows and macOS CI are green, run `gh release create v0.8.0` with the macOS dmg, the Windows zip and `SHA256SUMS`.
