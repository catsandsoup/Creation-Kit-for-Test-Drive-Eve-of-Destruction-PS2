import SwiftUI

/// ledger: WF2-START-01
@main
struct EODCreationKitApp: App {
    @State private var model = StudioAppModel()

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
                Button("Undo") {
                    Task { await model.undo() }
                }
                .keyboardShortcut("z", modifiers: .command)
                .disabled(!(model.activeScene?.canUndo ?? false))

                Button("Redo") {
                    Task { await model.redo() }
                }
                .keyboardShortcut("z", modifiers: [.command, .shift])
                .disabled(!(model.activeScene?.canRedo ?? false))
            }

            CommandMenu("Live") {
                Button("Connect / Launch Live eod") {
                    Task { await model.connectOrLaunchLiveEod() }
                }
                .disabled(!model.isEditingTrack)

                Button("Toggle Scene View / Drive (F4)") {
                    Task { await model.toggleF4DriveMode() }
                }
                .keyboardShortcut(.init("\u{F707}"), modifiers: [])
                .disabled(!(model.liveStatus?.connected ?? false))

                Button("Relaunch & Re-sync eod") {
                    Task { await model.relaunchAndResyncLiveEod() }
                }
                .disabled(!model.isEditingTrack)

                Divider()

                Button("Stop Live eod") {
                    Task { await model.stopLiveEod() }
                }
                .disabled(!(model.liveStatus?.processRunning ?? false))
            }
        }
    }
}
