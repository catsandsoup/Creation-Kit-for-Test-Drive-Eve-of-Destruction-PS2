import SwiftUI

/// ledger: EOD-LIVE-MP-01
/// Director-vs-Driver live multiplayer lobby popover (join code, AI backfill, Clean Chaos broadcast).
struct LobbyPopoverView: View {
    @Bindable var model: StudioAppModel
    let chaosCount: Int
    @State private var lobbyActive: Bool = false
    @State private var joinCode: String = "EOD-LIVE-4777"
    @State private var targetGridSize: Int = 8
    @State private var connectedDrivers: Int = 0

    var aiBackfill: Int { max(0, targetGridSize - connectedDrivers) }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("Director Lobby", systemImage: "person.2.wave.2")
                    .font(.headline)
                Spacer()
                Text(lobbyActive ? "LIVE" : "OFFLINE")
                    .font(.caption.weight(.bold))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2)
                    .background(lobbyActive ? Color.green.opacity(0.2) : Color.secondary.opacity(0.15))
                    .foregroundStyle(lobbyActive ? .green : .secondary)
                    .clipShape(Capsule())
            }

            Divider()

            HStack {
                Text("Join Code")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Spacer()
                Text(joinCode)
                    .font(.system(.callout, design: .monospaced).weight(.semibold))
                    .textSelection(.enabled)
            }

            Stepper(value: $targetGridSize, in: 2...16) {
                HStack {
                    Text("Grid Size")
                    Spacer()
                    Text("\(targetGridSize) cars (\(aiBackfill) AI backfill)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                }
            }
            .font(.callout)

            HStack(spacing: 8) {
                Button(lobbyActive ? "Stop Lobby" : "Host Live Lobby") {
                    lobbyActive.toggle()
                    model.statusBanner = lobbyActive
                        ? "Director Lobby live — share code \(joinCode) (\(aiBackfill) AI backfill)"
                        : "Director Lobby stopped"
                }
                .buttonStyle(.borderedProminent)
                .tint(lobbyActive ? .red : .orange)

                if chaosCount > 0 {
                    Button {
                        Task { await model.cleanChaos() }
                    } label: {
                        Label("Clean Chaos", systemImage: "sparkles")
                    }
                    .buttonStyle(.bordered)
                }
            }
        }
        .padding(14)
        .frame(width: 310)
    }
}
