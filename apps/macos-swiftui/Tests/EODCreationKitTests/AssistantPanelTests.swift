import AppKit
import SwiftUI
import XCTest
@testable import EODCreationKit

/// The assistant pane with what the core really sends. ledger: PLAT-AGENT-01
@MainActor
final class AssistantPanelTests: XCTestCase {
    private static let apps = """
    [{"provider": "claude_code", "name": "Claude", "found": true, "chats_here": true, "connected": false},
     {"provider": "codex", "name": "Codex", "found": true, "chats_here": true, "connected": true},
     {"provider": "antigravity", "name": "Antigravity", "found": true, "chats_here": false, "connected": false}]
    """
    private static let talk = """
    [{"id": 1, "who": "person", "text": "Put 6 cones across the road\\n📎 map.obj"},
     {"id": 2, "who": "action", "text": "Searched the library for “cone”"},
     {"id": 3, "who": "failed_action", "text": "Did not work: There is no ground here"},
     {"id": 4, "who": "action", "text": "Placed 6 objects"},
     {"id": 5, "who": "assistant", "text": "Six cones now stand **across the road**, just before the first bend.\\n\\n"}]
    """

    private func status(busy: Bool = false, version: Int = 1, items: String? = nil, apps: String? = nil, undoable: Int = 0) throws -> AssistantStatus {
        let more = [items.map { ", \"items\": \($0)" }, apps.map { ", \"providers\": \($0)" }].compactMap { $0 }.joined()
        let json = "{\"busy\": \(busy), \"version\": \(version), \"undoable\": \(undoable), \"scene_revision\": 3\(more)}"
        return try JSONDecoder().decode(AssistantStatus.self, from: Data(json.utf8))
    }

    private func draw(_ model: AssistantModel, _ name: String) throws {
        let pane = AIAssistantSidePane(assistant: model, selected: 4, selectedName: "Grandstand")
        let host = NSHostingView(rootView: pane.background(Color(nsColor: .windowBackgroundColor)))
        host.appearance = NSAppearance(named: .darkAqua)
        host.frame = NSRect(x: 0, y: 0, width: 320, height: 620)
        let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.1))
        let picture = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: picture)
        XCTAssertEqual(host.fittingSize.width, 320, name)
        if let keep = ProcessInfo.processInfo.environment["EOD_PANEL_PICTURES"] {
            let png = try XCTUnwrap(picture.representation(using: .png, properties: [:]))
            try png.write(to: URL(fileURLWithPath: keep).appendingPathComponent("\(name).png"))
        }
    }

    func testThePaneShowsEveryState() async throws {
        let model = AssistantModel(client: StudioClient())
        await model.take(try status(items: "[]"))
        try draw(model, "10_ai_a_none")
        await model.take(try status(apps: Self.apps))
        try draw(model, "10_ai_b_welcome")
        model.draft = "Turn them red"
        model.give([URL(fileURLWithPath: "/tmp/map.obj"), URL(fileURLWithPath: "/tmp/map.obj")])
        XCTAssertEqual(model.files.count, 1, "the same file twice")
        await model.take(try status(version: 2, items: Self.talk, undoable: 1))
        try draw(model, "10_ai_c_done")
        await model.take(try status(busy: true, version: 2))
        XCTAssertEqual(model.items.count, 5, "an unchanged chat stays")
        XCTAssertFalse(model.canSend, "one request at a time")
        try draw(model, "10_ai_d_busy")
        let problem = "[{\"id\": 9, \"who\": \"problem\", \"text\": \"Claude is not signed in. Open Terminal, run “claude”, sign in, and send your message again.\"}]"
        await model.take(try status(version: 3, items: problem))
        try draw(model, "10_ai_e_problem")
    }

    func testOnlyChangesOfTheTrackRefreshTheEditor() async throws {
        let model = AssistantModel(client: StudioClient())
        var refreshed = 0
        model.trackChanged = { refreshed += 1 }
        await model.take(try status(version: 1, items: "[{\"id\": 1, \"who\": \"person\", \"text\": \"Hi\"}]"))
        XCTAssertEqual(refreshed, 0)
        await model.take(try status(version: 2, items: Self.talk))
        XCTAssertEqual(refreshed, 1)
        await model.take(try status(version: 2))
        XCTAssertEqual(refreshed, 1)
    }

    func testNegativeNothingIsSentWithoutWordsOrAnAssistant() async throws {
        let model = AssistantModel(client: StudioClient())
        model.draft = "Hello"
        XCTAssertFalse(model.canSend, "nobody is there to answer")
        await model.take(try status(apps: Self.apps))
        XCTAssertTrue(model.canSend)
        model.draft = "  \n"
        XCTAssertFalse(model.canSend)
        model.draft = "Hello"
        model.provider = .antigravity
        XCTAssertFalse(model.canSend, "Antigravity cannot answer here")
        await model.send(selected: nil)
        XCTAssertEqual(model.draft, "Hello")
        await model.undoChanges()
        XCTAssertTrue(model.noteIsProblem && model.note != nil, "undoing nothing says so")
    }
}
