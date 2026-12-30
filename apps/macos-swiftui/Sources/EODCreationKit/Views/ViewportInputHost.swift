import AppKit
import MetalKit

/// Focus-scoped `MTKView` subclass handling Scene View hotkeys (`Q/W/E/R/X/K/G/Alt+G/H/F4`),
/// `RMB+WASD/Q/E` freecam flight, MacBook trackpad orbit/pan/pinch, and `F4` Drive keyboard
/// forwarding with zero macOS key-beep and automatic yield to Inspector/Asset text fields.
/// ledger: WF2-VIEW-01
final class InteractiveMetalView: MTKView {
    struct Callbacks {
        var isDriveMode: () -> Bool = { false }
        var orbitPivot: (FreecamPose) -> [Float] = { $0.pos }
        var onToggleF4: () -> Void = {}
        var onSelectTool: (ViewportTool) -> Void = { _ in }
        var onToggleGizmoSpace: () -> Void = {}
        var onToggleSnapping: () -> Void = {}
        var onDropToGround: (Bool) -> Void = { _ in }
        var onFocusSelected: () -> Void = {}
        var onPointer: (ViewportPointer.Step) -> Void = { _ in }
        var onClearSelection: () -> Void = {}
        var onHideSelected: () -> Void = {}
        /// Return or a right click: the line being drawn is finished.
        var onFinishDrawing: () -> Void = {}
        /// Wheel clicks, and whether they set the density. False leaves the wheel to the camera.
        var onBrushWheel: (Float, Bool) -> Bool = { _, _ in false }
        var onDeleteSelected: () -> Void = {}
        var onCameraPoseChanged: (FreecamPose) -> Void = { _ in }
        var onDriveKeysChanged: (Bool, [UInt8]) -> Void = { _, _ in }
        var onFocusChanged: (Bool) -> Void = { _ in }
    }

    var callbacks = Callbacks()
    var cameraPose = FreecamPose()

    private var rightMouseHeld = false
    private var rightMouseLooked = false
    /// How much of this view the picture fills, across and down. The rest is letterbox.
    var pictureScale = SIMD2<Float>(1, 1)
    private enum LeftButton { case up, pressed, dragging, cancelled }
    private var leftButton = LeftButton.up
    private var pressedAt: NSPoint = .zero
    private var cameraMovedAt: TimeInterval?
    private var pivot: [Float] = [0, 0, 0]
    private var pivotUsedAt: TimeInterval = -.infinity
    private var heldKeyCodes: Set<UInt16> = []
    private var heldShift = false
    private var lastDriveKeepalive: TimeInterval = 0

    private static weak var onScreen: InteractiveMetalView?

    /// Sends the keyboard to the picture, so its keys work without clicking in it first.
    static func takeKeys() {
        onScreen?.window?.makeFirstResponder(onScreen)
    }

    /// Where the cursor is on the picture, if it is on it.
    static func cursorOnPicture() -> (u: Float, v: Float)? {
        guard let view = onScreen, let window = view.window else { return nil }
        let event = NSApp.currentEvent.flatMap { $0.window === window && [.leftMouseDragged, .leftMouseUp].contains($0.type) ? $0 : nil }
        let p = view.picturePoint(event?.locationInWindow ?? window.mouseLocationOutsideOfEventStream)
        return isInside(p) ? p : nil
    }

    /// Editor keys work while the hierarchy or a button has the keyboard. True when the key was used.
    static func takesKeyFromElsewhere(_ event: NSEvent) -> Bool {
        guard let view = onScreen, let window = view.window, event.window === window, window.attachedSheet == nil,
              window.firstResponder !== view, !view.isTextInputFocused(), !view.callbacks.isDriveMode(),
              event.modifierFlags.isDisjoint(with: [.command, .control]) else { return false }
        let letters = "qwermxkgfh"
        let typed = event.charactersIgnoringModifiers?.lowercased() ?? ""
        guard [51, 53, 117].contains(event.keyCode) || (typed.count == 1 && letters.contains(typed)) else { return false }
        view.keyDown(with: event)
        view.heldKeyCodes.removeAll()
        return true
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
            heldKeyCodes.removeAll()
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
            u: p.u, v: p.v, ground: flags.contains(.control), align: flags.contains(.option)
        ))
    }

    override func mouseUp(with event: NSEvent) {
        defer { leftButton = .up }
        switch leftButton {
        case .pressed:
            let p = picturePoint(pressedAt)
            callbacks.onPointer(.click(p.u, p.v, alt: event.modifierFlags.contains(.option)))
        case .dragging:
            callbacks.onPointer(.endDrag(cancel: false))
        case .up, .cancelled:
            break
        }
    }

    override func otherMouseDragged(with event: NSEvent) {
        guard !callbacks.isDriveMode() else { return }
        let perPoint = 2 * depth(of: callbacks.orbitPivot(cameraPose)) * tan(cameraPose.fovDeg * .pi / 360) / max(240, Float(bounds.height))
        cameraPose.applyPan(dx: -Float(event.deltaX) * perPoint, dy: Float(event.deltaY) * perPoint)
        cameraMoved()
    }

    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        rightMouseHeld = true
        rightMouseLooked = false
    }

    override func rightMouseDragged(with event: NSEvent) {
        guard rightMouseHeld, !callbacks.isDriveMode() else { return }
        // Raw hardware mouse deltas with zero smoothing delay or screen-edge clamping.
        let dx = Float(event.deltaX)
        let dy = Float(-event.deltaY)
        if dx == 0 && dy == 0 { return }
        rightMouseLooked = true
        cameraPose.applyLook(dyaw: dx * 0.0045, dpitch: dy * 0.0045)
        cameraMoved()
    }

    override func rightMouseUp(with event: NSEvent) {
        if rightMouseHeld, !rightMouseLooked, !callbacks.isDriveMode() { callbacks.onFinishDrawing() }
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

        // A mouse wheel with Shift sets the brush size and with Control the density. macOS turns
        // Shift and the wheel sideways. Fingers on a trackpad always move the camera.
        if !event.hasPreciseScrollingDeltas, !event.modifierFlags.isDisjoint(with: [.shift, .control]) {
            let turn = Float(event.scrollingDeltaY + event.scrollingDeltaX)
            if callbacks.onBrushWheel(max(-3, min(3, turn)), event.modifierFlags.contains(.control)) { return }
        }

        let pivot = gesturePivot(event)
        let pivotDist = depth(of: pivot)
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
        let pivotDist = depth(of: gesturePivot(event))
        cameraPose.applyDolly(mag * pivotDist * 1.15)
        cameraMoved()
    }

    /// One point for a whole gesture, so that the picture turns around something that stays put.
    private func gesturePivot(_ event: NSEvent) -> [Float] {
        if event.phase == .began || event.timestamp - pivotUsedAt > 0.4 { pivot = callbacks.orbitPivot(cameraPose) }
        pivotUsedAt = event.timestamp
        return pivot
    }

    /// How far ahead a point is. Behind the camera or right in front of it, steps stay small but usable.
    private func depth(of p: [Float]) -> Float {
        let (_, _, f) = cameraPose.basis()
        let at = cameraPose.pos
        return max(4, (p[0] - at[0]) * f.0 + (p[1] - at[1]) * f.1 + (p[2] - at[2]) * f.2)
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

        // Delete and Forward Delete.
        if event.keyCode == 51 || event.keyCode == 117, !callbacks.isDriveMode(), !rightMouseHeld {
            if !event.isARepeat, leftButton == .up { callbacks.onDeleteSelected() }
            return
        }

        if event.keyCode == 36 || event.keyCode == 76, !callbacks.isDriveMode() {
            callbacks.onFinishDrawing()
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
        case "h": callbacks.onHideSelected()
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
            callbacks.onPointer(.lookAhead)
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
            rightMouseLooked = true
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
