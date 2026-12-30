import AppKit
import XCTest
@testable import EODCreationKit

/// Feeds real AppKit events to the picture and looks at what the camera, the mouse steps and the
/// keys did. ledger: WF2-VIEW-01
@MainActor
final class ViewportInputTests: XCTestCase {
    private var window: NSWindow!
    private var view: InteractiveMetalView!
    private var steps: [String] = []
    private var keys: [String] = []
    private let pivot: [Float] = [3, 1, 30]

    override func setUp() async throws {
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1280, height: 720), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        view = InteractiveMetalView(frame: NSRect(x: 0, y: 0, width: 1280, height: 720))
        view.isPaused = true
        view.cameraPose = FreecamPose(pos: [0, 6, 0], yaw: 0, pitch: -0.2)
        view.callbacks.orbitPivot = { [pivot] _ in pivot }
        view.callbacks.onPointer = { [weak self] in self?.steps.append(Self.name($0)) }
        view.callbacks.onDeleteSelected = { [weak self] in self?.keys.append("delete") }
        view.callbacks.onClearSelection = { [weak self] in self?.keys.append("clear") }
        view.callbacks.onSelectTool = { [weak self] in self?.keys.append($0.rawValue) }
        view.callbacks.onToggleF4 = { [weak self] in self?.keys.append("f4") }
        window.contentView?.addSubview(view)
        window.makeFirstResponder(view)
        steps = []
    }

    private static func name(_ step: ViewportPointer.Step) -> String {
        String(describing: step).prefix { $0 != "(" }.description
    }

    private func scroll(_ dx: Int32, _ dy: Int32, _ flags: CGEventFlags = [], phase: Int64 = 2, momentum: Int64 = 0) throws {
        let cg = try XCTUnwrap(CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: dy, wheel2: dx, wheel3: 0))
        cg.flags = flags
        cg.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
        cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: phase)
        cg.setIntegerValueField(.scrollWheelEventMomentumPhase, value: momentum)
        let event = try XCTUnwrap(NSEvent(cgEvent: cg))
        XCTAssertTrue(event.hasPreciseScrollingDeltas)
        view.scrollWheel(with: event)
    }

    private func key(_ code: UInt16, _ text: String, _ flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber,
            context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code
        ))
    }

    private func mouse(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat, _ flags: NSEvent.ModifierFlags = []) throws -> NSEvent {
        try XCTUnwrap(NSEvent.mouseEvent(
            with: type, location: NSPoint(x: x, y: y), modifierFlags: flags, timestamp: 0,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1
        ))
    }

    /// Where the pivot appears: sideways, up and ahead of the camera.
    private func pivotSeen() -> [Float] {
        let (r, u, f) = view.cameraPose.basis()
        let d = (pivot[0] - view.cameraPose.pos[0], pivot[1] - view.cameraPose.pos[1], pivot[2] - view.cameraPose.pos[2])
        return [r, u, f].map { d.0 * $0.0 + d.1 * $0.1 + d.2 * $0.2 }
    }

    func testOptionTwoFingersOrbitWithoutAJump() throws {
        let before = pivotSeen()
        let yaw = view.cameraPose.yaw
        try scroll(1, 0, .maskAlternate, phase: 1)
        XCTAssertLessThan(abs(view.cameraPose.pos[0]) + abs(view.cameraPose.pos[2]), 0.5, "the first touch must not jump")
        for _ in 0..<40 { try scroll(6, -2, .maskAlternate) }
        XCTAssertGreaterThan(abs(view.cameraPose.yaw - yaw), 0.3)
        for (a, b) in zip(before, pivotSeen()) { XCTAssertEqual(a, b, accuracy: 0.02, "the pivot moved in the picture") }
    }

    func testShiftTwoFingersPanSideways() throws {
        let start = view.cameraPose
        for _ in 0..<10 { try scroll(10, 0, .maskShift) }
        XCTAssertEqual(view.cameraPose.yaw, start.yaw)
        XCTAssertLessThan(view.cameraPose.pos[0], start.pos[0], "the picture follows the fingers")
        XCTAssertEqual(view.cameraPose.pos[2], start.pos[2], accuracy: 1e-3)
        // 100 points of finger travel move what is at the pivot's distance by 100 points.
        let depth = pivotSeen()[2]
        let perPoint = 2 * depth * tan(start.fovDeg * .pi / 360) / 720
        XCTAssertEqual(start.pos[0] - view.cameraPose.pos[0], 100 * perPoint, accuracy: 0.05)
    }

    func testTwoFingersAndPinchMoveAheadAndCoastingIsIgnored() throws {
        let start = view.cameraPose.pos
        try scroll(0, 30)
        XCTAssertGreaterThan(view.cameraPose.pos[2], start[2])
        let rested = view.cameraPose
        for _ in 0..<20 { try scroll(0, 40, phase: 0, momentum: 2) }
        XCTAssertEqual(view.cameraPose, rested, "the camera drifts after the fingers have left")
        view.magnify(with: Pinch())
        XCTAssertGreaterThan(view.cameraPose.pos[2], rested.pos[2])
        view.callbacks.isDriveMode = { true }
        let driving = view.cameraPose
        try scroll(0, 40)
        view.magnify(with: Pinch())
        XCTAssertEqual(view.cameraPose, driving, "the editor camera moves while driving")
    }

    func testClickDragAndEscape() throws {
        view.mouseDown(with: try mouse(.leftMouseDown, 600, 300))
        view.mouseDragged(with: try mouse(.leftMouseDragged, 601, 301))
        view.mouseUp(with: try mouse(.leftMouseUp, 601, 301))
        XCTAssertEqual(steps, ["press", "click"], "a trembling hand still clicks")
        steps = []
        view.mouseDown(with: try mouse(.leftMouseDown, 600, 300))
        view.mouseDragged(with: try mouse(.leftMouseDragged, 640, 300, .control))
        view.mouseUp(with: try mouse(.leftMouseUp, 640, 300))
        XCTAssertEqual(steps, ["press", "drag", "endDrag"])
        steps = []
        view.mouseDown(with: try mouse(.leftMouseDown, 600, 300))
        view.mouseDragged(with: try mouse(.leftMouseDragged, 640, 300))
        view.keyDown(with: try key(53, "\u{1b}"))
        view.mouseDragged(with: try mouse(.leftMouseDragged, 700, 300))
        view.mouseUp(with: try mouse(.leftMouseUp, 700, 300))
        XCTAssertEqual(steps, ["press", "drag", "endDrag"], "Escape ends the drag once")
        XCTAssertTrue(keys.isEmpty, "Escape during a drag keeps the selection")
    }

    func testKeysReachTheEditorFromThePictureAndTheHierarchyButNotFromTextFields() throws {
        view.keyDown(with: try key(51, "\u{7f}"))
        view.keyDown(with: try key(117, "\u{F728}"))
        view.keyDown(with: try key(53, "\u{1b}"))
        view.keyDown(with: try key(13, "w"))
        view.keyDown(with: try key(118, "\u{F707}"))
        XCTAssertEqual(keys, ["delete", "delete", "clear", "move", "f4"])
        keys = []

        let list = NSTableView(frame: NSRect(x: 0, y: 0, width: 50, height: 50))
        window.contentView?.addSubview(list)
        XCTAssertTrue(window.makeFirstResponder(list))
        XCTAssertTrue(InteractiveMetalView.takesKeyFromElsewhere(try key(51, "\u{7f}")))
        XCTAssertTrue(InteractiveMetalView.takesKeyFromElsewhere(try key(53, "\u{1b}")))
        XCTAssertFalse(InteractiveMetalView.takesKeyFromElsewhere(try key(125, "\u{F701}")), "arrows move through the list")
        XCTAssertFalse(InteractiveMetalView.takesKeyFromElsewhere(try key(2, "d", .command)))
        XCTAssertEqual(keys, ["delete", "clear"])
        keys = []

        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 80, height: 22))
        window.contentView?.addSubview(field)
        XCTAssertTrue(window.makeFirstResponder(field))
        for (code, text) in [(51, "\u{7f}"), (13, "w"), (53, "\u{1b}")] as [(UInt16, String)] {
            XCTAssertFalse(InteractiveMetalView.takesKeyFromElsewhere(try key(code, text)))
        }
        XCTAssertTrue(keys.isEmpty, "typing must never edit the track")
    }

    func testWheelReturnAndRightClickServeTheTools() throws {
        var turned: [String] = []
        view.callbacks.onFinishDrawing = { [weak self] in self?.keys.append("finish") }
        view.callbacks.onBrushWheel = { clicks, density in
            turned.append("\(clicks > 0 ? "more" : "less") \(density ? "density" : "size")")
            return true
        }
        func wheel(_ dx: Int32, _ dy: Int32, _ flags: CGEventFlags) throws {
            let cg = try XCTUnwrap(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 2, wheel1: dy, wheel2: dx, wheel3: 0))
            cg.flags = flags
            view.scrollWheel(with: try XCTUnwrap(NSEvent(cgEvent: cg)))
        }
        let start = view.cameraPose
        try wheel(2, 0, .maskShift)
        try wheel(0, -2, .maskControl)
        XCTAssertEqual(turned, ["more size", "less density"])
        XCTAssertEqual(view.cameraPose, start, "the wheel must not move the camera as well")
        try scroll(8, 0, .maskShift)
        XCTAssertEqual(turned.count, 2, "fingers with Shift still move the camera")
        XCTAssertNotEqual(view.cameraPose, start)

        view.keyDown(with: try key(36, "\r"))
        view.rightMouseDown(with: try mouse(.rightMouseDown, 600, 300))
        view.rightMouseUp(with: try mouse(.rightMouseUp, 600, 300))
        XCTAssertEqual(keys, ["finish", "finish"])
        view.rightMouseDown(with: try mouse(.rightMouseDown, 600, 300))
        view.keyDown(with: try key(13, "w"))
        view.stepTick(dt: 0.1)
        view.rightMouseUp(with: try mouse(.rightMouseUp, 600, 300))
        XCTAssertEqual(keys.count, 2, "flying around does not end the line")
    }

    func testToolSettingsReachTheCoreAsItExpectsThem() throws {
        let tools = EditTools()
        XCTAssertEqual(tools.body(for: .sceneEdit)["tool"] as? String, "none")
        XCTAssertEqual(tools.body(for: .terrainPaint)["tool"] as? String, "paint")
        tools.ground = .hole
        XCTAssertEqual(tools.body(for: .terrainPaint)["punch"] as? Bool, true)
        let size = tools.sculptSize
        XCTAssertTrue(tools.turnWheel(1, density: false, mode: .terrainPaint))
        XCTAssertGreaterThan(tools.sculptSize, size)
        XCTAssertFalse(tools.turnWheel(1, density: false, mode: .sceneEdit))
        tools.starting = .spline
        let start = try XCTUnwrap(tools.body(for: .sceneEdit)["start"] as? [String: any Sendable])
        XCTAssertEqual(start["kind"] as? String, "spline")
        tools.forgetLine()
        tools.path = PathRef(kind: .altRoute, index: 1)
        let path = try XCTUnwrap(tools.body(for: .navigation)["path"] as? [String: any Sendable])
        XCTAssertEqual(path["index"] as? Int, 1)
    }

    func testRightMouseLooksAroundAndFliesOnlyWhileHeld() throws {
        let start = view.cameraPose
        view.keyDown(with: try key(13, "w"))
        view.stepTick(dt: 0.1)
        XCTAssertEqual(view.cameraPose, start)
        view.rightMouseDown(with: try mouse(.rightMouseDown, 600, 300))
        view.keyDown(with: try key(13, "w"))
        for _ in 0..<10 { view.stepTick(dt: 0.05) }
        let (_, _, f) = start.basis()
        XCTAssertEqual(view.cameraPose.pos[2] - start.pos[2], f.2 * start.moveSpeed * 0.5, accuracy: 0.05)
        view.rightMouseUp(with: try mouse(.rightMouseUp, 600, 300))
        let stopped = view.cameraPose
        view.stepTick(dt: 0.1)
        XCTAssertEqual(view.cameraPose, stopped)
        XCTAssertEqual(keys, ["move"], "W picks the tool only when not flying")
    }
}

/// AppKit offers no way to make a pinch, so this one only says how far it went.
private final class Pinch: NSEvent {
    override var magnification: CGFloat { 0.1 }
    override var phase: NSEvent.Phase { .changed }
    override var timestamp: TimeInterval { 1 }
}
