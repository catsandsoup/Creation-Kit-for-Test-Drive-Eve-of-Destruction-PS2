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
            Text(live?.processRunning == true ? "Starting game…" : "Game not running")
                .foregroundStyle(.secondary)
        }
    }
}

/// Shows a see-through copy under the cursor while an asset is dragged in, and places it on drop.
/// ledger: WF2-VIEW-01
struct AssetDropDelegate: DropDelegate {
    let model: StudioAppModel
    let size: CGSize

    private func picturePoint(_ info: DropInfo) -> (u: Float, v: Float)? {
        guard size.width > 1, size.height > 1 else { return nil }
        let x = Float(info.location.x / size.width) * 2 - 1
        let y = Float(info.location.y / size.height) * 2 - 1
        let p = (u: (x / model.pictureScale.x + 1) / 2, v: (y / model.pictureScale.y + 1) / 2)
        return (0...1).contains(p.u) && (0...1).contains(p.v) ? p : nil
    }

    func validateDrop(info: DropInfo) -> Bool {
        model.liveStatus?.simMode != .drive && info.hasItemsConforming(to: [.utf8PlainText])
    }

    func dropEntered(info: DropInfo) {
        model.draggedAsset = nil
        guard let item = info.itemProviders(for: [.utf8PlainText]).first else { return }
        _ = item.loadObject(ofClass: NSString.self) { key, _ in
            guard let key = key as? String else { return }
            Task { @MainActor in model.draggedAsset = key }
        }
    }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        if let key = model.draggedAsset, let p = picturePoint(info) {
            model.pointer.send(.preview(key, p.u, p.v))
        }
        return DropProposal(operation: .copy)
    }

    func dropExited(info: DropInfo) {
        model.draggedAsset = nil
        model.pointer.send(.clearPreview)
    }

    func performDrop(info: DropInfo) -> Bool {
        guard let key = model.draggedAsset, let p = picturePoint(info) else {
            model.pointer.send(.clearPreview)
            return false
        }
        model.draggedAsset = nil
        let align = NSEvent.modifierFlags.contains(.control)
        Task { await model.placeAsset(model.assetItem(key), u: p.u, v: p.v, align: align) }
        return true
    }
}
