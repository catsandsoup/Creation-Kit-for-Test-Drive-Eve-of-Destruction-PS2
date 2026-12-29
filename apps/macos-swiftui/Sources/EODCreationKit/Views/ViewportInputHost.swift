import AppKit
import MetalKit

/// Focus-scoped `MTKView` subclass handling Scene View hotkeys (`Q/W/E/R/X/K/G/Alt+G/H/F4`),
/// `RMB+WASD/Q/E` freecam flight, MacBook trackpad orbit/pan/pinch, and `F4` Drive keyboard
/// forwarding with zero macOS key-beep and automatic yield to Inspector/Asset text fields.
/// ledger: WF2-VIEW-01
final class InteractiveMetalView: MTKView {
    struct Callbacks {
        var isDriveMode: () -> Bool = { false }
        var orbitPivot: () -> [Float] = { [0, 0, 0] }
        var onToggleF4: () -> Void = {}
        var onSelectTool: (ViewportTool) -> Void = { _ in }
        var onToggleGizmoSpace: () -> Void = {}
        var onToggleSnapping: () -> Void = {}
        var onDropToGround: (Bool) -> Void = { _ in }
        var onFocusSelected: () -> Void = {}
        var onPointer: (ViewportPointer.Step) -> Void = { _ in }
        var onClearSelection: () -> Void = {}
        var onToggleSelectionDisplay: () -> Void = {}
        var onCameraPoseChanged: (FreecamPose) -> Void = { _ in }
        var onDriveKeysChanged: (Bool, [UInt8]) -> Void = { _, _ in }
        var onFocusChanged: (Bool) -> Void = { _ in }
    }

    var callbacks = Callbacks()
    var cameraPose = FreecamPose()

    private var rightMouseHeld = false
    /// How much of this view the picture fills, across and down. The rest is letterbox.
    var pictureScale = SIMD2<Float>(1, 1)
    private enum LeftButton { case up, pressed, dragging, cancelled }
    private var leftButton = LeftButton.up
    private var pressedAt: NSPoint = .zero
    private var lastDragAt: NSPoint = .zero
    private var cameraMovedAt: TimeInterval?
    private var heldKeyCodes: Set<UInt16> = []
    private var heldShift = false
    private var lastDriveKeepalive: TimeInterval = 0

    private static weak var onScreen: InteractiveMetalView?

    /// Sends the keyboard to the picture, so its keys work without clicking in it first.
    static func takeKeys() {
        onScreen?.window?.makeFirstResponder(onScreen)
    }

    override var acceptsFirstResponder: Bool { true }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard window != nil else { return }
        Self.onScreen = self
        Self.takeKeys()
    }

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
        cancelDrag()
        callbacks.onDriveKeysChanged(false, [])
        callbacks.onFocusChanged(false)
        return ok
    }

    /// Where a spot in the window falls on the picture, 0 to 1 from the top left.
    private func picturePoint(_ inWindow: NSPoint) -> (u: Float, v: Float) {
        let at = convert(inWindow, from: nil)
        let x = Float(at.x / max(1, bounds.width)) * 2 - 1
        let y = Float(at.y / max(1, bounds.height)) * 2 - 1
        return ((x / pictureScale.x + 1) / 2, (1 - y / pictureScale.y) / 2)
    }

    private static func isInside(_ p: (u: Float, v: Float)) -> Bool {
        (0...1).contains(p.u) && (0...1).contains(p.v)
    }

    private func hover(at inWindow: NSPoint) {
        guard !callbacks.isDriveMode(), leftButton == .up, !rightMouseHeld else { return }
        let p = picturePoint(inWindow)
        callbacks.onPointer(Self.isInside(p) ? .hover(p.u, p.v) : .leave)
    }

    private func cameraMoved() {
        if cameraMovedAt == nil { callbacks.onPointer(.leave) }
        cameraMovedAt = CFAbsoluteTimeGetCurrent()
        callbacks.onCameraPoseChanged(cameraPose)
    }

    private func cancelDrag() {
        if leftButton == .dragging { callbacks.onPointer(.endDrag(cancel: true)) }
        if leftButton != .up { leftButton = .cancelled }
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        let options: NSTrackingArea.Options = [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect]
        addTrackingArea(NSTrackingArea(rect: .zero, options: options, owner: self))
    }

    override func mouseMoved(with event: NSEvent) {
        hover(at: event.locationInWindow)
    }

    override func mouseExited(with event: NSEvent) {
        if !callbacks.isDriveMode(), leftButton == .up { callbacks.onPointer(.leave) }
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let p = picturePoint(event.locationInWindow)
        guard !callbacks.isDriveMode(), Self.isInside(p) else { return }
        leftButton = .pressed
        pressedAt = event.locationInWindow
        lastDragAt = pressedAt
        callbacks.onPointer(.press(p.u, p.v))
    }

    override func mouseDragged(with event: NSEvent) {
        guard leftButton == .pressed || leftButton == .dragging else { return }
        let at = event.locationInWindow
        // A hand that trembles while clicking does not move things.
        if leftButton == .pressed, hypot(at.x - pressedAt.x, at.y - pressedAt.y) < 3 { return }
        leftButton = .dragging
        let p = picturePoint(at)
        let flags = event.modifierFlags
        callbacks.onPointer(.drag(
            u: p.u, v: p.v, dx: Float(at.x - lastDragAt.x), dy: Float(at.y - lastDragAt.y),
            ground: flags.contains(.control), align: flags.contains(.option)
        ))
        lastDragAt = at
    }

    override func mouseUp(with event: NSEvent) {
        defer { leftButton = .up }
        switch leftButton {
        case .pressed:
            let p = picturePoint(pressedAt)
            callbacks.onPointer(.click(p.u, p.v))
        case .dragging:
            callbacks.onPointer(.endDrag(cancel: false))
        case .up, .cancelled:
            break
        }
    }

    override func otherMouseDragged(with event: NSEvent) {
        guard !callbacks.isDriveMode() else { return }
        let distance = max(4, Self.dist3(cameraPose.pos, callbacks.orbitPivot()))
        let perPoint = 2 * distance * tan(cameraPose.fovDeg * .pi / 360) / max(240, Float(bounds.height))
        cameraPose.applyPan(dx: -Float(event.deltaX) * perPoint, dy: Float(event.deltaY) * perPoint)
        cameraMoved()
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
        cameraMoved()
    }

    override func rightMouseUp(with event: NSEvent) {
        rightMouseHeld = false
    }

    override func scrollWheel(with event: NSEvent) {
        guard !callbacks.isDriveMode() else { return }
        // The wheel sets the flying speed while looking around.
        if rightMouseHeld {
            let step: Float = event.scrollingDeltaY > 0 ? 1.1 : (event.scrollingDeltaY < 0 ? 1 / 1.1 : 1)
            cameraPose.moveSpeed = min(400, max(1, cameraPose.moveSpeed * step))
            return
        }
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
            cameraMoved()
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
            cameraMoved()
        }
    }

    override func magnify(with event: NSEvent) {
        guard !callbacks.isDriveMode() else { return }
        let mag = Float(event.magnification)
        if mag == 0 { return }
        // Proportional MacBook pinch-to-dolly scaled to current pivot distance.
        let pivotDist = max(4.0, Self.dist3(cameraPose.pos, callbacks.orbitPivot()))
        cameraPose.applyDolly(mag * pivotDist * 1.15)
        cameraMoved()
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

        // Escape cancels a drag, or clears the selection.
        if event.keyCode == 53, !callbacks.isDriveMode() {
            if leftButton == .dragging { cancelDrag() } else { callbacks.onClearSelection() }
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

        // Look again at what is under the cursor once the camera has come to rest.
        if let moved = cameraMovedAt, CFAbsoluteTimeGetCurrent() - moved > 0.15 {
            cameraMovedAt = nil
            if let window { hover(at: window.mouseLocationOutsideOfEventStream) }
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
            cameraMoved()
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
