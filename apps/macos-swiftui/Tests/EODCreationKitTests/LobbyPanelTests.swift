import AppKit
import SwiftUI
import XCTest
@testable import EODCreationKit

/// The Director Lobby panel in every state the game can report. ledger: EOD-LIVE-MP-01
@MainActor
final class LobbyPanelTests: XCTestCase {
    private func status(_ lobby: String) throws -> LiveSessionStatus {
        let json = """
        {"connected": true, "process_running": true, "crashed": false, "sim_mode": "edit_live", "port": 1,
         "surface": {"backend": "eodf_mmap", "width": 1280, "height": 720}, "fps": 60, "frame_time_ms": 16,
         "renderer_backend": "", "map_name": "", "stderr_tail": [], "lobby": \(lobby)}
        """
        return try JSONDecoder().decode(LiveSessionStatus.self, from: Data(json.utf8))
    }

    private func lobby(_ stage: String, hosting: Bool, players: String = "", edits: Int = 0, message: String = "") -> String {
        """
        {"stage": "\(stage)", "hosting": \(hosting), "code": "\(hosting ? "K7RTM" : "")", "invite_link": "https://example.test/#K7RTM",
         "track": "Woodly", "can_start": true, "edits": \(edits), "players": [\(players)], "message": "\(message)"}
        """
    }

    private func player(_ name: String, me: Bool = false, host: Bool = false, shown: String? = nil, waits: Bool = false) -> String {
        """
        {"name": "\(name)", "me": \(me), "host": \(host), "ready": true, "ping_ms": 24, "waits_for_next_race": \(waits),
         "edits_refused": 0\(shown.map { ", \"edits_shown\": \($0)" } ?? "")}
        """
    }

    private func draw(_ model: StudioAppModel, _ name: String) throws -> NSSize {
        let host = NSHostingView(rootView: LobbyPopoverView(model: model, chaosCount: 3).background(Color(nsColor: .windowBackgroundColor)))
        host.appearance = NSAppearance(named: .darkAqua)
        host.frame = NSRect(origin: .zero, size: host.fittingSize)
        let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        let picture = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: picture)
        if let keep = ProcessInfo.processInfo.environment["EOD_PANEL_PICTURES"] {
            let png = try XCTUnwrap(picture.representation(using: .png, properties: [:]))
            try png.write(to: URL(fileURLWithPath: keep).appendingPathComponent("\(name).png"))
        }
        return host.fittingSize
    }

    func testThePanelShowsTheRealLobby() throws {
        let model = StudioAppModel()
        let ann = player("Ann", me: true, host: true)
        let guests = [player("Ben", shown: "12"), player("Cleo", shown: "6"), player("Dee"), player("Eli", waits: true)]
        let all = ([ann] + guests).joined(separator: ",")
        let alone = try draw(model, "9_lobby_a_none")
        for (name, state) in [
            ("b_opening", lobby("opening", hosting: true)),
            ("c_waiting", lobby("waiting", hosting: true, players: ann)),
            ("d_racing", lobby("racing", hosting: true, players: all, edits: 12)),
            ("e_guest", lobby("racing", hosting: false, players: all, edits: 12)),
            ("f_failed", lobby("failed", hosting: false, message: "Nobody has this garage code. Ask your friend for a new one."))
        ] {
            model.liveStatus = try status(state)
            let size = try draw(model, "9_lobby_\(name)")
            XCTAssertEqual(size.width, alone.width, name)
            XCTAssertLessThan(size.height, 560, name)
        }
    }

    func testEachFriendsLineSaysWhatTheirGameShows() throws {
        let all = [player("Ann", host: true), player("Ben", shown: "12"), player("Cleo", shown: "6"), player("Dee"), player("Eli", waits: true)]
        let made = try XCTUnwrap(status(lobby("racing", hosting: true, players: all.joined(separator: ","), edits: 12)).lobby)
        XCTAssertEqual(made.players.map { $0.note(edits: made.edits, hosting: true) }, [
            "Director", "24 ms", "Receiving edits, 50 %", "Needs a newer game to see edits", "Joins the next race"
        ])
    }

    func testNegativeAWrongCodeIsExplainedAndStartsNoGame() async {
        let model = StudioAppModel()
        await model.runLobby(["do": "join", "code": "EOD-LIVE-4777"])
        XCTAssertEqual(model.errorBanner?.contains("5 letters and digits"), true, model.errorBanner ?? "no message")
        XCTAssertNil(model.liveStatus?.lobby)
        XCTAssertFalse(model.lobbyBusy)
    }
}
