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
        do {
            let normal: [Float]? = alignNormal ? [0.0, 1.0, 0.0] : nil
            let outcome = try await client.dropEntityToGround(
                entityId: entityId,
                groundY: 0.0,
                alignNormal: normal
            )
            performAlignmentHaptic()
            await refreshActiveScene()
            await refreshOverlayFrame()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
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

    func addRulerPoint(_ point: [Float]) async {
        do {
            _ = try await client.addRulerPoint(point)
            performAlignmentHaptic()
            await refreshActiveScene()
            await refreshOverlayFrame()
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
