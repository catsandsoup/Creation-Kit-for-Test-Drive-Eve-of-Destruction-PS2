import AppKit
import SwiftUI
import XCTest
@testable import EODCreationKit

/// Draws the panels of every editing mode with a real project behind them. With `EOD_PANEL_PICTURES`
/// set to a folder, the pictures are kept there to look at. ledger: WF2-EDIT-01
@MainActor
final class PanelTests: XCTestCase {
    private var folder: URL!

    override func setUp() async throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("eod-panels-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    override func tearDown() async throws {
        try FileManager.default.removeItem(at: folder)
    }

    private func makeModel() async throws -> StudioAppModel {
        let model = StudioAppModel()
        model.projectsDir = folder.path
        let made = await model.createProject(
            name: "Panels", description: "", author: "", version: "1.0.0", trackName: "Blank",
            gameMode: "racing", weather: "bright_day", origin: .blank(preset: "km1")
        )
        XCTAssertTrue(made, model.errorBanner ?? "")
        return model
    }

    private func draw(_ view: some View, _ name: String, width: CGFloat = 330, height: CGFloat = 900) throws {
        let host = NSHostingView(rootView: view.frame(width: width, height: height).background(Color(nsColor: .windowBackgroundColor)))
        host.appearance = NSAppearance(named: .darkAqua)
        host.frame = NSRect(x: 0, y: 0, width: width, height: height)
        let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        let picture = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: picture)
        let png = try XCTUnwrap(picture.representation(using: .png, properties: [:]))
        XCTAssertGreaterThan(png.count, 4000, "\(name) is empty")
        if let keep = ProcessInfo.processInfo.environment["EOD_PANEL_PICTURES"] {
            try png.write(to: URL(fileURLWithPath: keep).appendingPathComponent("\(name).png"))
        }
    }

    func testEveryModeHasAPanelAndItsTools() async throws {
        let model = try await makeModel()
        let route: [[String: any Sendable]] = [[-40, 0], [40, 0], [40, 60], [-40, 60]].map { (p: [Float]) in
            ["pos": [p[0], 0, p[1]], "race_half_width_m": Float(6), "outer_half_width_m": Float(9)]
        }
        await model.edit(["cmd": "set_nav_main_route", "closed": true, "points": route])
        await model.edit(["cmd": "start_path", "path": ["kind": "spline", "name": "Hill Road", "width_m": 8, "conformation": "bridge", "road": true] as [String: any Sendable], "pos": [0, 0, 0]])
        await model.edit(["cmd": "edit_path", "path": PathRef(kind: .spline, id: 1).body, "change": ["edit": "add", "pos": [30, 0, 0]] as [String: any Sendable]])
        await model.edit(["cmd": "start_path", "path": ["kind": "decal", "name": "Finish", "width_m": 3] as [String: any Sendable], "pos": [0, 0, 0]])
        XCTAssertNil(model.errorBanner)
        let scene = try XCTUnwrap(model.activeScene)
        XCTAssertEqual(scene.paths.map(\.name).sorted(), ["Finish", "Hill Road", "Main"])
        let tools = model.tools

        try draw(TerrainPaintPanelView(model: model, tools: tools, terrain: try XCTUnwrap(scene.terrain)), "1_paint")
        tools.ground = .raise
        try draw(TerrainPaintPanelView(model: model, tools: tools, terrain: try XCTUnwrap(scene.terrain)), "2_shape")
        tools.path = scene.paths.first { $0.name == "Finish" }?.path
        try draw(TerrainDecalsPanelView(model: model, tools: tools), "3_decals")
        try draw(FoliagePaintPanelView(model: model, tools: tools, foliageCount: 12), "4_foliage")
        tools.path = PathRef(kind: .mainRoute)
        await model.checkTrack()
        XCTAssertEqual(tools.issues?.isEmpty, false, "a road without checkpoints has something to fix")
        try draw(NavigationPanelView(model: model, tools: tools, scene: scene), "5_navigation")
        let spline = try XCTUnwrap(scene.paths.first { $0.name == "Hill Road" })
        tools.path = spline.path
        try draw(SplinePanelView(model: model, tools: tools, spline: spline), "6_spline")
        try draw(SceneHierarchyView(model: model, scene: scene), "7_hierarchy", width: 270)
        for mode in [TrackEditMode.terrainPaint, .foliagePaint, .terrainDecals, .navigation] {
            try draw(ModeToolsPill(model: model, tools: tools, mode: mode).padding(), "8_\(mode.rawValue)", width: 420, height: 60)
        }

        // Escape lets go of the line, Delete removes it, and one Undo brings it back.
        XCTAssertTrue(model.escapeLine())
        XCTAssertFalse(model.escapeLine())
        tools.path = spline.path
        let deleted = await model.deleteFromLine()
        XCTAssertTrue(deleted)
        XCTAssertNil(tools.path)
        XCTAssertEqual(model.paths(.spline).count, 0)
        await model.undo()
        XCTAssertEqual(model.paths(.spline).count, 1)
    }

    func testDrawingWithoutAGameSaysWhatIsMissing() async throws {
        let model = try await makeModel()
        model.startLine(.spline)
        XCTAssertNil(model.tools.starting)
        XCTAssertTrue(model.errorBanner?.contains("Start the game") == true)
    }
}
