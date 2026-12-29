import AppKit
import Foundation

extension StudioAppModel {
    func performAlignmentHaptic() {
        NSHapticFeedbackManager.defaultPerformer.perform(.alignment, performanceTime: .now)
    }

    func setViewportTool(_ tool: ViewportTool) async {
        do {
            _ = try await client.setViewportTool(tool)
            await refreshActiveScene()
            await refreshOverlayFrame()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func setGizmoSpace(_ space: GizmoSpace) async {
        do {
            _ = try await client.setGizmoSpace(space)
            await refreshActiveScene()
            await refreshOverlayFrame()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func toggleGizmoSpace() async {
        do {
            let outcome = try await client.toggleGizmoSpace()
            await refreshActiveScene()
            await refreshOverlayFrame()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func toggleSnapping() async {
        do {
            let outcome = try await client.toggleSnapping()
            performAlignmentHaptic()
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func updateSnapping(
        enabled: Bool? = nil,
        moveStep: [Float]? = nil,
        rotateDeg: Float? = nil,
        scaleStep: [Float]? = nil,
        forgeSnap: Bool? = nil
    ) async {
        do {
            _ = try await client.setSnapping(
                enabled: enabled,
                moveStep: moveStep,
                rotateDeg: rotateDeg,
                scaleStep: scaleStep,
                forgeSnap: forgeSnap
            )
            await refreshActiveScene()
            await refreshOverlayFrame()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func dropSelectedToGround(alignNormal: Bool) async {
        guard let entityId = selectedEntityId else {
            showStatusToast("Select an entity first to drop to ground")
            return
        }
        guard liveStatus?.connected == true else {
            showStatusToast("The game must be running to find the ground")
            return
        }
        pointer.send(.dropToGround(entityId, align: alignNormal))
    }

    func forgeSnapSelectedToNearest() async {
        guard let entityId = selectedEntityId,
              let targetId = overlayFrame.forgeSnapTargetId else {
            showStatusToast("Move entity within 1.5 m of another piece to Forge-snap")
            return
        }
        do {
            let outcome = try await client.snapEntityToForgeSocket(
                entityId: entityId,
                targetEntityId: targetId,
                offsetLocal: [0.0, 0.0, 0.0]
            )
            performAlignmentHaptic()
            await refreshActiveScene()
            await refreshOverlayFrame()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func clearRuler() async {
        do {
            let outcome = try await client.clearRuler()
            await refreshActiveScene()
            await refreshOverlayFrame()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func setViewportDisplay(
        selectionDisplay: SelectionDisplayMode? = nil,
        projection: ViewportProjection? = nil
    ) async {
        do {
            _ = try await client.setViewportDisplay(
                selectionDisplay: selectionDisplay,
                projection: projection
            )
            await refreshActiveScene()
            await refreshOverlayFrame()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func toggleSelectionDisplay() async {
        let current = activeScene?.viewport.selectionDisplay ?? .full
        let next: SelectionDisplayMode = (current == .full) ? .none : .full
        await setViewportDisplay(selectionDisplay: next)
    }

    func streamFreecamPose(_ pose: FreecamPose) {
        freecamPose = pose
        // Zero-Task wait-free single-slot overwrite into persistent TCP_NODELAY Rust streamer.
        client.pushFreecamPoseNow(pos: pose.pos, yaw: pose.yaw, pitch: pose.pitch)
    }

    func buildLockstepOverlay(pose: FreecamPose, aspect: Float) -> OverlayFrame {
        guard activeScene != nil else { return .empty }
        return client.buildOverlayFrameNow(
            camera: pose,
            selectedEntityId: selectedEntityId,
            aspect: max(0.2, aspect)
        )
    }

    func sendDriveInput(focused: Bool, vkKeys: [UInt8]) {
        Task {
            try? await client.liveSendDriveInput(focused: focused, vkKeys: vkKeys)
        }
    }

    func focusSelectedEntity() {
        guard let ent = selectedEntity, ent.transform.count >= 15 else { return }
        let target: [Float] = [ent.transform[12], ent.transform[13], ent.transform[14]]
        let (_, _, f) = freecamPose.basis()
        freecamPose.pos = [target[0] - f.0 * 10.0, target[1] - f.1 * 10.0 + 2.5, target[2] - f.2 * 10.0]
        cameraSyncToken &+= 1
        streamFreecamPose(freecamPose)
        showStatusToast("Focused \(ent.name)")
    }

    func assetItem(_ key: String) -> AssetSearchItem {
        assetResult?.items.first(where: { $0.key == key })
            ?? AssetSearchItem(
                tab: .objects,
                key: key,
                name: key.components(separatedBy: "/").last ?? key,
                category: "Props",
                archiveRel: "",
                detail: "",
                thumbArchiveRel: nil,
                thumbMember: nil
            )
    }

    /// Puts an object where the cursor points, or in the middle of the view.
    func placeAsset(_ item: AssetSearchItem, u: Float = 0.5, v: Float = 0.5, align: Bool = false) async {
        guard liveStatus?.connected == true else {
            await spawnRetailAsset(item)
            return
        }
        pointer.send(.place(item, u, v, align: align))
    }

    func grabCar(_ slot: UInt32) async {
        guard let car = try? await client.liveQueryRaceCars().first(where: { $0.slot == slot }) else { return }
        grabbedCarSlot = slot
        grabbedCarPos = car.pos
        grabbedCarVel = [0, 0, 0]
        performAlignmentHaptic()
        showStatusToast("Grabbed car \(slot). Release to throw it.")
    }

    func dragGrabbedCar(dx: Float, dy: Float, commit: Bool) {
        guard let slot = grabbedCarSlot else { return }
        if commit {
            let throwVel: [Float] = [
                max(-60, min(60, grabbedCarVel[0])),
                max(-30, min(45, grabbedCarVel[1])),
                max(-60, min(60, grabbedCarVel[2]))
            ]
            let pos = grabbedCarPos
            grabbedCarSlot = nil
            performAlignmentHaptic()
            Task { try? await client.liveSetCarPose(slot: slot, pos: pos, vel: throwVel, zeroVel: false) }
            showStatusToast("Released car \(slot)")
            return
        }
        let (r, up, _) = freecamPose.basis()
        let dist = max(6.0, sqrt(
            pow(grabbedCarPos[0] - freecamPose.pos[0], 2) +
            pow(grabbedCarPos[1] - freecamPose.pos[1], 2) +
            pow(grabbedCarPos[2] - freecamPose.pos[2], 2)
        ))
        let scale = dist * 0.004
        let vx = (r.0 * dx + up.0 * dy) * scale
        let vy = (r.1 * dx + up.1 * dy) * scale
        let vz = (r.2 * dx + up.2 * dy) * scale
        grabbedCarPos = [grabbedCarPos[0] + vx, max(0.5, grabbedCarPos[1] + vy), grabbedCarPos[2] + vz]
        grabbedCarVel = [vx * 22.0, vy * 22.0, vz * 22.0]
        let targetPos = grabbedCarPos
        Task { try? await client.liveSetCarPose(slot: slot, pos: targetPos, vel: nil, zeroVel: true) }
    }

    func refreshOverlayFrame() async {
        guard activeScene != nil else {
            overlayFrame = .empty
            return
        }
        do {
            let frame = try await client.buildOverlayFrame(
                camera: freecamPose,
                selectedEntityId: selectedEntityId,
                aspect: max(0.2, viewportAspect)
            )
            overlayFrame = frame
        } catch {
            // Non-fatal overlay refresh
        }
    }
}
