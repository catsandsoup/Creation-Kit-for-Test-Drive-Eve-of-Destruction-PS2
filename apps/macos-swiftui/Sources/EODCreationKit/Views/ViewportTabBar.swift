import SwiftUI

/// The `Scene View | Game View` tabs above the viewport.
/// ledger: WF2-VIEW-01
struct ViewportTabBar: View {
    @Bindable var model: StudioAppModel

    var body: some View {
        let live = model.liveStatus
        let connected = live?.connected ?? false
        let inGame = live?.simMode == .drive

        HStack(spacing: 12) {
            Picker("View", selection: Binding(
                get: { inGame },
                set: { game in Task { await model.showGameView(game) } }
            )) {
                Text("Game View").tag(true)
                Text("Scene View").tag(false)
            }
            .labelsHidden()
            .pickerStyle(.segmented)
            .fixedSize()
            .disabled(!connected)
            .help("Drive in the Game View, edit in the Scene View (F4)")

            if !inGame {
                Button {
                    Task { await model.toggleSceneViewRuns() }
                } label: {
                    Image(systemName: model.sceneViewRuns ? "pause.fill" : "play.fill")
                        .frame(width: 16)
                }
                .buttonStyle(.borderless)
                .disabled(!connected)
                .help(model.sceneViewRuns
                    ? "Pause the race while editing"
                    : "Let the race run while editing")
                .accessibilityLabel(model.sceneViewRuns ? "Pause race" : "Run race")
            }

            Spacer()

            if !inGame, let selected = model.selectedEntity {
                Text("1 selected: \(selected.name)")
                    .lineLimit(1)
                    .foregroundStyle(.secondary)
            }
            gameState(connected: connected, live: live)
        }
        .font(.caption)
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(.bar)
    }

    @ViewBuilder
    private func gameState(connected: Bool, live: LiveSessionStatus?) -> some View {
        if connected, let live {
            HStack(spacing: 5) {
                if let sync = model.lastDeltaSync, sync.failedCount > 0 {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                    Text("\(sync.failedCount) not shown in game")
                        .help(sync.problems.joined(separator: "\n"))
                } else {
                    Circle().fill(.green).frame(width: 7, height: 7)
                    Text("Live")
                }
                Text(String(format: "%.0f FPS", live.fps))
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
        } else {
            Text(live?.processRunning != true ? "Game not running" : live?.lobby?.stage == .waiting ? "In the lobby" : "Starting game…")
                .foregroundStyle(.secondary)
        }
    }
}
