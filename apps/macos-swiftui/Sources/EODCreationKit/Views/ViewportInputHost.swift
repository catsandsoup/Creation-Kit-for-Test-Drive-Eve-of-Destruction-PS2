import AppKit
import MetalKit

/// Focus-scoped `MTKView` subclass handling Scene View hotkeys (`Q/W/E/R/X/K/G/Alt+G/H/F4`),
/// `RMB+WASD/Q/E` freecam flight, MacBook trackpad orbit/pan/pinch, and `F4` Drive keyboard
/// forwarding with zero macOS key-beep and automatic yield to Inspector/Asset text fields.
/// ledger: WF2-VIEW-01
final class InteractiveMetalView: MTKView {
    struct Callbacks {
        var isDriveMode: () -> Bool = { false }
        var isRulerTool: () -> Bool = { false }
        var activeTool: () -> ViewportTool = { .select }
        var orbitPivot: () -> [Float] = { [0, 0, 0] }
        var onToggleF4: () -> Void = {}
        var onSelectTool: (ViewportTool) -> Void = { _ in }
        var onToggleGizmoSpace: () -> Void = {}
        var onToggleSnapping: () -> Void = {}
        var onDropToGround: (Bool) -> Void = { _ in }
        var onFocusSelected: () -> Void = {}
        var onGizmoDragDelta: (Float, Float, Bool) -> Void = { _, _, _ in }
        var onLeftClickPick: (Float, Float, Int, Int) -> Bool = { _, _, _, _ in false }
        var onToggleSelectionDisplay: () -> Void = {}
        var onRulerClickWorld: ([Float]) -> Void = { _ in }
        var onCameraPoseChanged: (FreecamPose) -> Void = { _ in }
        var onDriveKeysChanged: (Bool, [UInt8]) -> Void = { _, _ in }
        var onFocusChanged: (Bool) -> Void = { _ in }
    }

    var callbacks = Callbacks()
    var cameraPose = FreecamPose()

    private var rightMouseHeld = false
    private var leftDraggingGizmo = false
    private var lastLeftDragLoc: NSPoint = .zero
    private var heldKeyCodes: Set<UInt16> = []
    private var heldShift = false
    private var lastDriveKeepalive: TimeInterval = 0

    override var acceptsFirstResponder: Bool { true }

    override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok {
            callbacks.onFocusChanged(true)
        }
        return ok
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        heldKeyCodes.removeAll()
        rightMouseHeld = false
        callbacks.onDriveKeysChanged(false, [])
        callbacks.onFocusChanged(false)
        return ok
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let loc = convert(event.locationInWindow, from: nil)
        if !callbacks.isDriveMode(), callbacks.isRulerTool() {
            let pt = raycastGroundPlane(viewPoint: loc)
            if let pt {
                callbacks.onRulerClickWorld(pt)
            }
            return
        }
        if !callbacks.isDriveMode(), bounds.width > 1, bounds.height > 1 {
            let u = Float(loc.x / bounds.width)
            let v = Float(1.0 - loc.y / bounds.height)
            let px = Int(u * 1280.0)
            let py = Int(v * 720.0)
            // First try grabbing a live AI car or selecting an entity/retail object.
            let grabbedCar = callbacks.onLeftClickPick(u, v, px, py)
            let tool = callbacks.activeTool()
            if grabbedCar || tool == .move || tool == .rotate || tool == .scale || tool == .skew {
                leftDraggingGizmo = true
                lastLeftDragLoc = loc
            }
        }
    }

    override func mouseDragged(with event: NSEvent) {
        guard leftDraggingGizmo, !callbacks.isDriveMode() else { return }
        let loc = convert(event.locationInWindow, from: nil)
        let dx = Float(loc.x - lastLeftDragLoc.x)
        let dy = Float(loc.y - lastLeftDragLoc.y)
        lastLeftDragLoc = loc
        if dx != 0 || dy != 0 {
            callbacks.onGizmoDragDelta(dx, dy, false)
        }
    }

    override func mouseUp(with event: NSEvent) {
        if leftDraggingGizmo {
            leftDraggingGizmo = false
            callbacks.onGizmoDragDelta(0, 0, true)
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        rightMouseHeld = true
    }

    override func rightMouseDragged(with event: NSEvent) {
        guard rightMouseHeld, !callbacks.isDriveMode() else { return }
        // Raw hardware mouse deltas with zero smoothing delay or screen-edge clamping.
        let dx = Float(event.deltaX)
        let dy = Float(-event.deltaY)
        if dx == 0 && dy == 0 { return }
        cameraPose.applyLook(dyaw: dx * 0.0045, dpitch: dy * 0.0045)
        callbacks.onCameraPoseChanged(cameraPose)
    }

    override func rightMouseUp(with event: NSEvent) {
        rightMouseHeld = false
    }

    override func scrollWheel(with event: NSEvent) {
        guard !callbacks.isDriveMode() else { return }
        // Kill macOS trackpad coasting inertia so camera stops dead the instant fingers lift.
        if !event.momentumPhase.isEmpty { return }

        let pivot = callbacks.orbitPivot()
        let pivotDist = max(4.0, Self.dist3(cameraPose.pos, pivot))
        let viewW = max(320.0, Float(bounds.width))
        let viewH = max(240.0, Float(bounds.height))
        let mods = event.modifierFlags

        if event.hasPreciseScrollingDeltas {
            let dx = Float(event.scrollingDeltaX)
            let dy = Float(event.scrollingDeltaY)
            if dx == 0 && dy == 0 { return }

            if mods.contains(.option) {
                // 1:1 MacBook Option + Two-Finger Drag orbit scaled directly to viewport size.
                let dyaw = (dx / viewW) * Float.pi * 1.5
                let dpitch = (dy / viewH) * Float.pi * 1.15
                cameraPose.applyOrbit(pivot: pivot, dyaw: dyaw, dpitch: dpitch)
            } else if mods.contains(.shift) {
                // 1:1 MacBook Shift + Two-Finger Drag pan in world-units-per-pixel at pivot depth.
                let worldPerPx = (2.0 * pivotDist * tan(cameraPose.fovDeg * .pi / 360.0)) / viewH
                cameraPose.applyPan(dx: -dx * worldPerPx, dy: dy * worldPerPx)
            } else {
                // Crisp proportional two-finger scroll dolly along camera forward axis.
                cameraPose.applyDolly(dy * (pivotDist / viewH) * 2.2)
            }
            callbacks.onCameraPoseChanged(cameraPose)
        } else {
            let dx = Float(event.scrollingDeltaX)
            let dy = Float(event.scrollingDeltaY)
            if dx == 0 && dy == 0 { return }

            if mods.contains(.option) {
                cameraPose.applyOrbit(pivot: pivot, dyaw: dx * 0.04, dpitch: dy * 0.04)
            } else if mods.contains(.shift) {
                cameraPose.applyPan(dx: -dx * pivotDist * 0.03, dy: dy * pivotDist * 0.03)
            } else {
                cameraPose.applyDolly(dy * pivotDist * 0.12)
            }
            callbacks.onCameraPoseChanged(cameraPose)
        }
    }

    override func magnify(with event: NSEvent) {
        guard !callbacks.isDriveMode() else { return }
        let mag = Float(event.magnification)
        if mag == 0 { return }
        // Proportional MacBook pinch-to-dolly scaled to current pivot distance.
        let pivotDist = max(4.0, Self.dist3(cameraPose.pos, callbacks.orbitPivot()))
        cameraPose.applyDolly(mag * pivotDist * 1.15)
        callbacks.onCameraPoseChanged(cameraPose)
    }

    private static func dist3(_ a: [Float], _ b: [Float]) -> Float {
        guard a.count >= 3, b.count >= 3 else { return 12.0 }
        let dx = a[0] - b[0], dy = a[1] - b[1], dz = a[2] - b[2]
        return sqrt(dx * dx + dy * dy + dz * dz)
    }

    override func flagsChanged(with event: NSEvent) {
        heldShift = event.modifierFlags.contains(.shift)
        if callbacks.isDriveMode() {
            emitDriveKeys(focused: true)
        }
    }

    override func keyDown(with event: NSEvent) {
        // Yield cleanly if a text field / search bar is active or Command shortcut is pressed.
        if isTextInputFocused() || event.modifierFlags.contains(.command) {
            super.keyDown(with: event)
            return
        }

        // F4 toggles Scene View <-> Game View (Drive) regardless of mode.
        if event.keyCode == 118 {
            heldKeyCodes.removeAll()
            callbacks.onToggleF4()
            return
        }

        heldKeyCodes.insert(event.keyCode)

        if callbacks.isDriveMode() {
            emitDriveKeys(focused: true)
            return
        }

        // In Scene View, RMB+WASD/Q/E flies camera (handled in stepTick at 60 Hz).
        if rightMouseHeld {
            return
        }

        // Single-key Scene View hotkeys (zero macOS key-beep).
        guard !event.isARepeat else { return }
        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        switch chars {
        case "q": callbacks.onSelectTool(.select)
        case "w": callbacks.onSelectTool(.move)
        case "e": callbacks.onSelectTool(.rotate)
        case "r":
            callbacks.onSelectTool(event.modifierFlags.contains(.shift) ? .skew : .scale)
        case "m": callbacks.onSelectTool(.ruler)
        case "x": callbacks.onToggleGizmoSpace()
        case "k": callbacks.onToggleSnapping()
        case "g": callbacks.onDropToGround(event.modifierFlags.contains(.option))
        case "f": callbacks.onFocusSelected()
        case "h": callbacks.onToggleSelectionDisplay()
        default: break
        }
    }

    override func keyUp(with event: NSEvent) {
        heldKeyCodes.remove(event.keyCode)
        if callbacks.isDriveMode() {
            emitDriveKeys(focused: true)
        }
    }

    /// Called at 60 Hz from `MTKViewDelegate.draw(in:)` to integrate freecam flight & drive keepalive.
    func stepTick(dt: Float) {
        if callbacks.isDriveMode() {
            let now = CFAbsoluteTimeGetCurrent()
            if !heldKeyCodes.isEmpty || (now - lastDriveKeepalive) >= 0.15 {
                lastDriveKeepalive = now
                emitDriveKeys(focused: window?.firstResponder === self)
            }
            return
        }

        guard rightMouseHeld, !heldKeyCodes.isEmpty else { return }
        var fwd: Float = 0
        var right: Float = 0
        var up: Float = 0
        if heldKeyCodes.contains(13) { fwd += 1 } // W
        if heldKeyCodes.contains(1)  { fwd -= 1 } // S
        if heldKeyCodes.contains(2)  { right += 1 } // D
        if heldKeyCodes.contains(0)  { right -= 1 } // A
        if heldKeyCodes.contains(14) { up += 1 } // E
        if heldKeyCodes.contains(12) { up -= 1 } // Q

        if fwd != 0 || right != 0 || up != 0 {
            cameraPose.applyFly(forward: fwd, right: right, up: up, dt: dt, boost: heldShift)
            callbacks.onCameraPoseChanged(cameraPose)
        }
    }

    private func isTextInputFocused() -> Bool {
        guard let responder = window?.firstResponder else { return false }
        return responder is NSTextView || responder is NSTextField
    }

    private func emitDriveKeys(focused: Bool) {
        var vks: [UInt8] = []
        vks.reserveCapacity(heldKeyCodes.count + 1)
        for code in heldKeyCodes {
            if let vk = Self.macKeyCodeToWinVK(code) {
                vks.append(vk)
            }
        }
        if heldShift { vks.append(0x10) }
        callbacks.onDriveKeysChanged(focused, vks)
    }

    private func raycastGroundPlane(viewPoint: NSPoint) -> [Float]? {
        guard bounds.width > 1, bounds.height > 1 else { return nil }
        let ndcX = Float((viewPoint.x / bounds.width) * 2.0 - 1.0)
        let ndcY = Float((viewPoint.y / bounds.height) * 2.0 - 1.0)
        let aspect = Float(bounds.width / bounds.height)
        let tanHalf = tan(cameraPose.fovDeg * .pi / 360.0)
        let (r, u, f) = cameraPose.basis()
        let dirX = f.0 + r.0 * (ndcX * tanHalf * aspect) + u.0 * (ndcY * tanHalf)
        let dirY = f.1 + r.1 * (ndcX * tanHalf * aspect) + u.1 * (ndcY * tanHalf)
        let dirZ = f.2 + r.2 * (ndcX * tanHalf * aspect) + u.2 * (ndcY * tanHalf)
        if abs(dirY) < 1e-4 { return nil }
        let t = -cameraPose.pos[1] / dirY
        guard t > 0.2 && t < 5000.0 else { return nil }
        return [
            cameraPose.pos[0] + dirX * t,
            0.0,
            cameraPose.pos[2] + dirZ * t
        ]
    }

    /// Maps macOS virtual keyCodes to Windows VK codes expected by `eod-recomp/runtime/platform/keyboard_input.h`.
    private static func macKeyCodeToWinVK(_ code: UInt16) -> UInt8? {
        switch code {
        case 13: return 0x57 // W
        case 0:  return 0x41 // A
        case 1:  return 0x53 // S
        case 2:  return 0x44 // D
        case 12: return 0x51 // Q
        case 14: return 0x45 // E
        case 15: return 0x52 // R
        case 8:  return 0x43 // C
        case 49: return 0x20 // Space (brake/handbrake)
        case 36: return 0x0D // Return
        case 53: return 0x1B // Escape
        case 123: return 0x25 // Left Arrow
        case 126: return 0x26 // Up Arrow
        case 124: return 0x27 // Right Arrow
        case 125: return 0x28 // Down Arrow
        default: return nil
        }
    }
}
