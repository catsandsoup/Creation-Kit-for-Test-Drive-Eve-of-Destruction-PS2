import AppKit
import Foundation

/// What the Edit menu and the keyboard do with the selected object, from the picture and from the
/// hierarchy alike. Text fields keep their own Cut, Copy, Paste and Undo.
/// ledger: WF2-EDIT-01
extension StudioAppModel {
    /// Object keys do nothing in the painting modes, where they would delete things nobody sees selected.
    private var objectToEdit: UInt64? {
        guard let scene = activeScene, scene.mode == .sceneEdit || scene.mode == .navigation else { return nil }
        return selectedEntityId
    }

    func deleteSelected() async {
        if await deleteFromLine() { return }
        guard let id = objectToEdit else { return }
        await deleteEntity(id)
    }

    func duplicateSelected() async {
        guard let id = objectToEdit else { return }
        await duplicateEntity(id)
    }

    func hideOrShowSelected() async {
        guard let id = objectToEdit, let entity = selectedEntity else { return }
        await updateEntityMeta(entityId: id, visible: !entity.visible)
    }

    func copySelected(cut: Bool) async {
        guard let id = objectToEdit else { return }
        do {
            let outcome = try await cut ? client.cutEntity(entityId: id) : client.copyEntity(entityId: id)
            if cut { await refreshActiveScene() }
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    /// Under the cursor when it is over the picture, otherwise beside the original.
    func paste() async {
        guard let scene = activeScene, scene.mode == .sceneEdit || scene.mode == .navigation else { return }
        do {
            var spot: [Float]?
            if liveStatus?.connected == true, let cursor = InteractiveMetalView.cursorOnPicture() {
                spot = try await pointer.link.run("place_at", ["u": cursor.u, "v": cursor.v]).pos
            }
            let outcome = try await client.pasteEntity(position: spot)
            await refreshActiveScene()
            selectedEntityId = activeScene?.entities.last?.id
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    // MARK: Edit menu

    enum EditAction { case cut, copy, paste, selectAll, undo, redo, duplicate }

    /// A text field that is being typed in comes first.
    func perform(_ action: EditAction) {
        if let text = NSApp.keyWindow?.firstResponder as? NSText {
            switch action {
            case .cut: text.cut(nil)
            case .copy: text.copy(nil)
            case .paste: text.paste(nil)
            case .selectAll: text.selectAll(nil)
            case .undo: text.undoManager?.undo()
            case .redo: text.undoManager?.redo()
            case .duplicate: break
            }
            return
        }
        Task {
            switch action {
            case .cut: await copySelected(cut: true)
            case .copy: await copySelected(cut: false)
            case .paste: await paste()
            case .undo: if activeScene?.canUndo == true { await undo() }
            case .redo: if activeScene?.canRedo == true { await redo() }
            case .duplicate: await duplicateSelected()
            case .selectAll: break
            }
        }
    }

    // MARK: Keys pressed while the hierarchy has the keyboard

    func startEditorKeys() {
        guard editorKeyMonitor == nil else { return }
        editorKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            MainActor.assumeIsolated { InteractiveMetalView.takesKeyFromElsewhere(event) } ? nil : event
        }
    }

    func stopEditorKeys() {
        if let monitor = editorKeyMonitor { NSEvent.removeMonitor(monitor) }
        editorKeyMonitor = nil
    }

    // MARK: Dragging an object out of the library

    /// Over the picture the game shows the object, see-through, where it would stand.
    func dragFromLibrary(_ item: AssetSearchItem) {
        guard !libraryDragCancelled, liveStatus?.simMode != .drive else { return }
        if draggedAsset == nil {
            draggedAsset = item
            NSCursor.dragCopy.push()
        }
        guard item.tab == .objects else { return }
        if let at = InteractiveMetalView.cursorOnPicture() {
            pointer.send(.preview(item.key, at.u, at.v))
        } else {
            pointer.send(.clearPreview)
        }
    }

    func dropFromLibrary() {
        libraryDragCancelled = false
        guard let item = draggedAsset else { return }
        draggedAsset = nil
        NSCursor.pop()
        guard let at = InteractiveMetalView.cursorOnPicture() else { return pointer.send(.clearPreview) }
        guard item.tab == .objects else {
            Task { await setMaterial(item) }
            return
        }
        let align = NSEvent.modifierFlags.contains(.control)
        Task { await placeAsset(item, u: at.u, v: at.v, align: align) }
    }

    /// Escape. The mouse button is still down, so the rest of this drag is ignored.
    func cancelLibraryDrag() -> Bool {
        guard draggedAsset != nil else { return false }
        libraryDragCancelled = true
        draggedAsset = nil
        NSCursor.pop()
        pointer.send(.clearPreview)
        return true
    }

    // MARK: Camera

    /// What the camera turns around and measures its steps by: the selected object while it is in
    /// view, otherwise whatever the middle of the picture shows.
    func cameraPivot(_ pose: FreecamPose) -> [Float] {
        let (_, _, f) = pose.basis()
        func ahead(_ p: [Float]) -> (depth: Float, off: Float) {
            let d = [p[0] - pose.pos[0], p[1] - pose.pos[1], p[2] - pose.pos[2]]
            let depth = d[0] * f.0 + d[1] * f.1 + d[2] * f.2
            return (depth, sqrt(max(0, d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - depth * depth)))
        }
        if let m = selectedEntity?.transform, m.count >= 15 {
            let at = [m[12], m[13], m[14]]
            let seen = ahead(at)
            if seen.depth > 1, seen.off < seen.depth { return at }
        }
        let depth = lookedAt.map { ahead($0).depth } ?? 0
        let reach = depth > 1 ? depth : 20
        return [pose.pos[0] + f.0 * reach, pose.pos[1] + f.1 * reach, pose.pos[2] + f.2 * reach]
    }

    func focusSelectedEntity() async {
        guard let entity = selectedEntity else { return }
        do {
            guard let camera = try await pointer.link.run("frame", ["entity_id": entity.id]).camera else { return }
            freecamPose.pos = camera.pos
            freecamPose.pitch = camera.pitch
            cameraSyncToken &+= 1
            streamFreecamPose(freecamPose)
            showStatusToast("Focused \(entity.name)")
        } catch {
            errorBanner = error.localizedDescription
        }
    }
}
