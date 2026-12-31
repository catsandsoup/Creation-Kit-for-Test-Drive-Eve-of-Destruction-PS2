# Windows WinUI 3 Native Shell (`apps/windows-winui3`)

Native Windows 11 Fluent **WinUI 3** (`Microsoft.WindowsAppSDK`) desktop studio shell in C# mirroring `apps/macos-swiftui` 1:1 over the identical Rust core (`crates/eod-ffi` -> `eod_ffi.dll`) and bundled `eod-kit-mcp.exe`.

- **Design Authority:** `reference/windows_hig/WINDOWS_FLUENT_HIG_AND_WINUI3_GUIDE.md` & `reference/wf2_modding/` ("WF2 Brain, Windows 11 Fluent Pro-App Body")
- **Build & Bundle (Pure Rust):** `cargo xtask bundle-windows`
- **Automated Tests:** `dotnet test apps/windows-winui3/Tests/EODCreationKit.Tests/EODCreationKit.Tests.csproj -c Release -p:Platform=x64`
