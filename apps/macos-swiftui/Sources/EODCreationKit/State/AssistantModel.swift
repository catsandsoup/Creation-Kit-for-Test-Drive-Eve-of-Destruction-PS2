import Foundation
import Observation

/// The assistant chat beside the picture. ledger: PLAT-AGENT-01
@MainActor
@Observable
final class AssistantModel {
    static let starters = [
        "Line the outside of every sharp corner with tires",
        "Build a jump on the longest straight",
        "Check the race route and fix what is wrong",
        "Bring in the map I drop here, with its textures and racing line"
    ]

    private(set) var items: [ChatItem] = []
    private(set) var apps: [AssistantApp] = []
    private(set) var busy = false
    private(set) var undoable: UInt64 = 0
    var draft = ""
    var files: [URL] = []
    /// What the last button did, or why it could not.
    var note: String?
    var noteIsProblem = false
    var paneShown = false
    var provider: AssistantProvider = .claude

    @ObservationIgnored private let link: AssistantLink
    @ObservationIgnored private var version: UInt64?
    @ObservationIgnored private var lastEdit: UInt64 = 0
    @ObservationIgnored private var watching: Task<Void, Never>?
    /// Called when the assistant changed the track.
    @ObservationIgnored var trackChanged: () async -> Void = {}

    init(client: StudioClient) {
        link = AssistantLink(client: client)
    }

    var chatApps: [AssistantApp] { apps.filter(\.chatsHere) }
    var canSend: Bool {
        !busy && !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && chatApps.contains { $0.provider == provider }
    }

    func start() {
        watching?.cancel()
        watching = Task { [weak self] in
            await self?.run("listen")
            if let self, !chatApps.contains(where: { $0.provider == self.provider }), let first = chatApps.first {
                provider = first.provider
            }
            while !Task.isCancelled {
                guard let self else { return }
                await self.poll()
                try? await Task.sleep(for: .milliseconds(busy ? 150 : 800))
            }
        }
    }

    /// Leaving the track ends what is being done to it.
    func leave() {
        watching?.cancel()
        watching = nil
        if busy { Task { await stop() } }
    }

    private func poll() async {
        guard let status = try? await link.run("status", ["seen": version ?? 0]) else { return }
        await take(status)
    }

    func take(_ status: AssistantStatus) async {
        busy = status.busy
        undoable = status.undoable
        version = status.version
        if let apps = status.providers { self.apps = apps }
        if let text = status.message {
            note = text
            noteIsProblem = false
        }
        guard let items = status.items, items != self.items else { return }
        self.items = items
        let edit = items.last { $0.who == .action || $0.who == .failedAction }?.id ?? 0
        if edit != lastEdit {
            lastEdit = edit
            await trackChanged()
        }
    }

    private func run(_ action: String, _ fields: [String: any Sendable] = [:]) async {
        note = nil
        do {
            await take(try await link.run(action, fields))
        } catch {
            note = error.localizedDescription
            noteIsProblem = true
        }
    }

    func send(selected: UInt64?) async {
        guard canSend else { return }
        var fields: [String: any Sendable] = ["provider": provider.rawValue, "text": draft, "files": files.map(\.path)]
        fields["selected"] = selected
        await run("send", fields)
        guard !noteIsProblem || note == nil else { return }
        draft = ""
        files = []
    }

    func stop() async { await run("stop") }
    func undoChanges() async { await run("undo_changes") }
    func clear() async { await run("clear") }
    func connect(_ app: AssistantProvider) async { await run("connect", ["provider": app.rawValue]) }

    func give(_ urls: [URL]) {
        for url in urls where url.isFileURL && !files.contains(url) { files.append(url) }
    }
}
