import Darwin
import Metal
import SwiftUI

/// ledger: WF2-START-01
@main
struct EODCreationKitApp: App {
    @State private var model = StudioAppModel()

    init() {
        if CommandLine.arguments.contains("--qa-smoke") {
            Self.runQaSmokeAndExit()
        }
    }

    private static func runQaSmokeAndExit() -> Never {
        guard let device = MTLCreateSystemDefaultDevice() else {
            fputs("{\"qa_smoke_ok\":false,\"error\":\"no Metal GPU device\"}\n", stderr)
            fflush(stderr)
            Darwin.exit(1)
        }
        let client = StudioClient()
        let sema = DispatchSemaphore(value: 0)
        final class SmokeBox: @unchecked Sendable {
            var payload = "{\"qa_smoke_ok\":false}"
            var code: Int32 = 1
        }
        let box = SmokeBox()
        let gpuName = device.name.replacingOccurrences(of: "\"", with: "'")
        Task.detached {
            do {
                let retail = try await client.detectRetail()
                let summary = try await client.catalogSummary()
                box.payload = "{\"qa_smoke_ok\":true,\"metal_device\":\"\(gpuName)\",\"disc_valid\":\(retail.discValid),\"indexed\":\(summary.indexed)}"
                box.code = 0
            } catch {
                let msg = error.localizedDescription.replacingOccurrences(of: "\"", with: "'")
                box.payload = "{\"qa_smoke_ok\":false,\"error\":\"\(msg)\"}"
                box.code = 1
            }
            sema.signal()
        }
        if sema.wait(timeout: .now() + 3.0) == .timedOut {
            fputs("{\"qa_smoke_ok\":false,\"error\":\"qa-smoke timed out\"}\n", stderr)
            fflush(stderr)
            Darwin.exit(1)
        }
        print(box.payload)
        fflush(stdout)
        Darwin.exit(box.code)
    }

    var body: some Scene {
        WindowGroup("EOD Creation Kit") {
            Group {
                if let scene = model.activeScene {
                    TrackEditorView(model: model, scene: scene)
                } else {
                    StartScreenView(model: model)
                }
            }
            .preferredColorScheme(.dark)
            .tint(.orange)
            .accentColor(.orange)
            .task {
                await model.bootstrap()
            }
        }
        .defaultSize(width: 1380, height: 860)
        .windowToolbarStyle(.unified)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("New Blank Track Project...") {
                    model.openNewProject(mode: .blank)
                }
                .keyboardShortcut("n", modifiers: .command)

                Button("New Project From Retail Template...") {
                    model.openNewProject(mode: .template(model.templates.first))
                }
                .keyboardShortcut("n", modifiers: [.command, .shift])
            }

            CommandGroup(replacing: .saveItem) {
                Button("Save Current Mode") {
                    Task { await model.saveCurrentMode() }
                }
                .keyboardShortcut("s", modifiers: .command)
                .disabled(!model.isEditingTrack)

                Button("Save All") {
                    Task { await model.saveAll() }
                }
                .keyboardShortcut("s", modifiers: [.command, .shift])
                .disabled(!model.isEditingTrack)
            }

            CommandGroup(replacing: .undoRedo) {
                Button("Undo") { model.perform(.undo) }
                .keyboardShortcut("z", modifiers: .command)

                Button("Redo") { model.perform(.redo) }
                .keyboardShortcut("z", modifiers: [.command, .shift])
            }

            CommandGroup(replacing: .pasteboard) {
                Button("Cut") { model.perform(.cut) }.keyboardShortcut("x", modifiers: .command)
                Button("Copy") { model.perform(.copy) }.keyboardShortcut("c", modifiers: .command)
                Button("Paste") { model.perform(.paste) }.keyboardShortcut("v", modifiers: .command)
                Button("Duplicate") { model.perform(.duplicate) }
                    .keyboardShortcut("d", modifiers: .command)
                    .disabled(model.selectedEntityId == nil)
                // No shortcut here: it would take the Delete key away from text fields.
                Button("Delete") { Task { await model.deleteSelected() } }
                    .disabled(model.selectedEntityId == nil)
                Divider()
                Button("Select All") { model.perform(.selectAll) }.keyboardShortcut("a", modifiers: .command)
            }

            CommandMenu("Live") {
                Button("Start Game") {
                    Task { await model.connectOrLaunchLiveEod() }
                }
                .disabled(!model.isEditingTrack)

                Button("Switch Between Game View and Scene View") {
                    Task { await model.toggleF4DriveMode() }
                }
                .keyboardShortcut(.init("\u{F707}"), modifiers: [])
                .disabled(!(model.liveStatus?.connected ?? false))

                Button("Restart Game") {
                    Task { await model.relaunchAndResyncLiveEod() }
                }
                .disabled(!model.isEditingTrack)

                Divider()

                Button("Stop Game") {
                    Task { await model.stopLiveEod() }
                }
                .disabled(!(model.liveStatus?.processRunning ?? false))
            }
        }

        Settings {
            SettingsConsentView()
        }
    }
}
