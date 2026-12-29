import SwiftUI

/// ledger: WF2-START-01
@main
struct EODCreationKitApp: App {
    @State private var model = StudioAppModel()

    var body: some Scene {
        WindowGroup("EOD Creation Kit") {
            StartScreenView(model: model)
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
        }
    }
}
