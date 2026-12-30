import SwiftUI

/// ledger: EOD-LIVE-MP-01
/// Hosting an online race from the editor, or joining a friend's. It is the game's own online play:
/// friends need only the game and the garage code.
struct LobbyPopoverView: View {
    @Bindable var model: StudioAppModel
    let chaosCount: Int
    @State private var cars = 8
    @State private var laps = 5
    @State private var typedCode = ""
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Label("Director Lobby", systemImage: "person.2.wave.2")
                .font(.headline)
            if let lobby = model.liveStatus?.lobby {
                if lobby.stage == .failed {
                    failed(lobby)
                } else {
                    room(lobby)
                }
            } else {
                welcome
            }
        }
        .padding(16)
        .frame(width: 340)
    }

    // MARK: Not in a lobby

    private var welcome: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("You are the Director: you change the track while your friends race on it. They need only the game and your garage code.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)

            Stepper(value: $cars, in: 2...16) {
                LabeledContent("Cars in the race", value: "\(cars)").monospacedDigit()
            }
            .help("Friends take the places of computer drivers")
            Stepper(value: $laps, in: 1...50) {
                LabeledContent("Laps", value: "\(laps)").monospacedDigit()
            }
            Button {
                Task { await model.runLobby(["do": "host", "cars": cars, "laps": laps]) }
            } label: {
                Text("Host a Lobby").frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)
            .tint(.orange)
            .controlSize(.large)
            .disabled(model.lobbyBusy || model.activeScene == nil)

            Divider()

            Text("Or drive on a friend's track")
                .font(.subheadline.weight(.medium))
            HStack {
                TextField("Garage code", text: $typedCode)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit(join)
                Button("Join", action: join)
                    .disabled(model.lobbyBusy || typedCode.isEmpty)
            }
            Text("The game starts over when you host or join. Your track is kept.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private func join() {
        Task { await model.runLobby(["do": "join", "code": typedCode]) }
    }

    // MARK: In a lobby

    @ViewBuilder
    private func room(_ lobby: LobbyStatus) -> some View {
        if lobby.hosting && !lobby.code.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                Text("Garage code").font(.caption).foregroundStyle(.secondary)
                HStack {
                    Text(lobby.code)
                        .font(.system(.title, design: .monospaced).weight(.semibold))
                        .textSelection(.enabled)
                    Spacer()
                    Button(copied ? "Copied" : "Copy Invite Link") {
                        NSPasteboard.general.clearContents()
                        copied = NSPasteboard.general.setString(lobby.inviteLink, forType: .string)
                    }
                    .help(lobby.inviteLink)
                }
            }
            .padding(12)
            .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        }

        HStack(spacing: 8) {
            if lobby.stage == .opening { ProgressView().controlSize(.small) }
            Text(headline(lobby)).font(.callout)
        }

        if !lobby.players.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                ForEach(Array(lobby.players.enumerated()), id: \.offset) { _, player in
                    row(player, lobby: lobby)
                }
            }
        }

        if !lobby.message.isEmpty {
            Label(lobby.message, systemImage: "exclamationmark.triangle")
                .font(.caption)
                .foregroundStyle(.orange)
                .fixedSize(horizontal: false, vertical: true)
        }

        if lobby.hosting { directorHelp }

        HStack {
            if lobby.hosting {
                if lobby.stage == .racing {
                    Button("End Race") { Task { await model.runLobby(["do": "end_race"]) } }
                } else {
                    Button("Start Race") { Task { await model.runLobby(["do": "start"]) } }
                        .buttonStyle(.borderedProminent)
                        .tint(.orange)
                        .disabled(!lobby.canStart)
                }
            }
            Spacer()
            Button(lobby.hosting ? "Close Lobby" : "Leave", role: .destructive) {
                Task { await model.runLobby(["do": "leave"]) }
            }
        }
        .disabled(model.lobbyBusy)
    }

    private func headline(_ lobby: LobbyStatus) -> String {
        switch (lobby.stage, lobby.hosting) {
        case (.opening, true): "Opening the lobby…"
        case (.opening, false): "Looking for the lobby…"
        case (.waiting, true): lobby.players.count > 1 ? "Ready when you are." : "Send the code to your friends."
        case (.waiting, false): "Waiting for the host to start the race."
        case (.racing, true): "Racing. Everything you edit appears in every game."
        case (.racing, false): "Racing. Drive in the Game View."
        case (.failed, _): ""
        }
    }

    private func row(_ player: LobbyPlayer, lobby: LobbyStatus) -> some View {
        HStack {
            Image(systemName: player.host ? "wand.and.stars" : "steeringwheel")
                .foregroundStyle(.secondary)
                .frame(width: 20)
            Text(player.me ? "\(player.name) (you)" : player.name)
                .lineLimit(1)
            Spacer()
            Text(player.note(edits: lobby.edits, hosting: lobby.hosting))
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
        }
        .font(.callout)
        .accessibilityElement(children: .combine)
    }

    private var directorHelp: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("**Permanent** objects are part of your track and stay.")
            Text("**Chaos** objects are for this race: drop them in front of people, then sweep them all away.")
            HStack {
                Picker("Place as", selection: $model.placementLayer) {
                    Text("Permanent").tag(EntityLayer.permanent)
                    Text("Chaos").tag(EntityLayer.chaos)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                Button("Clean Chaos") { Task { await model.cleanChaos() } }
                    .disabled(chaosCount == 0)
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func failed(_ lobby: LobbyStatus) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(lobby.message, systemImage: "exclamationmark.triangle")
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
            Button("Back to Editing") { Task { await model.runLobby(["do": "leave"]) } }
                .disabled(model.lobbyBusy)
        }
    }
}
