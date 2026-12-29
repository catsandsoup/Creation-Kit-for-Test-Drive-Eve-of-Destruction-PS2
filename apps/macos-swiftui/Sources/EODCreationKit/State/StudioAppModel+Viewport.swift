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

    func focusSelectedEntity() {
        guard let ent = selectedEntity, ent.transform.count >= 15 else { return }
        let target: [Float] = [ent.transform[12], ent.transform[13], ent.transform[14]]
        let (_, _, f) = freecamPose.basis()
        freecamPose.pos = [target[0] - f.0 * 10.0, target[1] - f.1 * 10.0 + 2.5, target[2] - f.2 * 10.0]
        cameraSyncToken &+= 1
        streamFreecamPose(freecamPose)
        showStatusToast("Focused \(ent.name)")
    }

    func dropAssetByKey(_ key: String, atNormalized u: Float, v: Float) async {
        let item = assetResult?.items.first(where: { $0.key == key })
            ?? AssetSearchItem(
                tab: .objects,
                key: key,
                name: key.components(separatedBy: "::").last ?? key,
                category: "Props",
                archiveRel: "",
                detail: "",
                thumbArchiveRel: nil,
                thumbMember: nil
            )
        let worldPos = freecamPose.raycastCursorPlacement(
            u: u,
            v: v,
            aspect: max(0.2, viewportAspect),
            groundY: 0.0
        )
        await spawnRetailAsset(item, at: worldPos)
        if activeScene?.viewport.tool == .select {
            await setViewportTool(.move)
        }
        performAlignmentHaptic()
    }

    func applyViewportGizmoDrag(dx: Float, dy: Float, commit: Bool) {
        if grabbedCarSlot != nil {
            dragGrabbedCar(dx: dx, dy: dy, commit: commit)
            return
        }
        guard let ent = selectedEntity, !ent.frozen,
              let vp = activeScene?.viewport else { return }
        if commit {
            performAlignmentHaptic()
            return
        }
        var trs = pendingGizmoDrag?.0 == ent.id ? pendingGizmoDrag!.1 : AffineTRS.fromMat4(ent.transform)
        let (r, up, _) = freecamPose.basis()
        let snap = vp.snapping
        switch vp.tool {
        case .move:
            let scale: Float = 0.04
            trs.posX += (r.0 * dx + up.0 * dy) * scale
            trs.posY += (r.1 * dx + up.1 * dy) * scale
            trs.posZ += (r.2 * dx + up.2 * dy) * scale
            if snap.enabled, let step = snap.moveStep.first, step > 0.01 {
                trs.posX = (trs.posX / step).rounded() * step
                trs.posY = (trs.posY / step).rounded() * step
                trs.posZ = (trs.posZ / step).rounded() * step
            }
        case .rotate:
            trs.rotY += dx * 0.6
            if snap.enabled, snap.rotateDeg > 0.1 {
                trs.rotY = (trs.rotY / snap.rotateDeg).rounded() * snap.rotateDeg
            }
        case .scale:
            let factor = max(0.1, 1.0 + (dx + dy) * 0.008)
            trs.scaleX = max(0.1, trs.scaleX * factor)
            trs.scaleY = max(0.1, trs.scaleY * factor)
            trs.scaleZ = max(0.1, trs.scaleZ * factor)
        case .skew:
            trs.skewXY += dx * 0.005
            trs.skewXZ += dy * 0.005
        case .select, .ruler:
            return
        }
        // Single-slot coalescing: never queue 120 Tasks/sec during mouse drag.
        pendingGizmoDrag = (ent.id, trs)
        guard !gizmoDragInFlight else { return }
        gizmoDragInFlight = true
        Task { [weak self] in
            defer { self?.gizmoDragInFlight = false }
            while let next = self?.pendingGizmoDrag {
                self?.pendingGizmoDrag = nil
                await self?.applyTransform(entityId: next.0, trs: next.1)
            }
        }
    }

    /// Raycasts against live AI cars first (grabbing them mid-race via `car.pose`),
    /// then against Scene Hierarchy entities (including populated retail `.TRK` objects & barriers),
    /// and fires `inspect.click` for retail world picking.
    func pickOrGrabAtViewport(u: Float, v: Float, pixelX: Int, pixelY: Int) -> Bool {
        let aspect = max(0.2, viewportAspect)
        let (rayOrigin, rayDir) = cameraRay(u: u, v: v, aspect: aspect)

        // 1. Check live AI/player cars first (sphere radius 4.0m).
        var bestCar: (LiveCarState, Float)?
        for car in liveCars where car.pos.count >= 3 {
            let center: [Float] = [car.pos[0], car.pos[1] + 1.0, car.pos[2]]
            if let t = raySphereHit(origin: rayOrigin, dir: rayDir, center: center, radius: 4.0) {
                if bestCar == nil || t < bestCar!.1 {
                    bestCar = (car, t)
                }
            }
        }
        if let (car, _) = bestCar {
            grabbedCarSlot = car.slot
            grabbedCarPos = car.pos
            grabbedCarVel = [0, 0, 0]
            performAlignmentHaptic()
            showStatusToast("Grabbed Car #\(car.slot) — drag & release to throw")
            Task { try? await client.liveSetCarPose(slot: car.slot, pos: car.pos, vel: nil, zeroVel: true) }
            return true
        }

        // 2. Check Scene Hierarchy entities (including populated retail .TRK props & barriers).
        if let entities = activeScene?.entities {
            var bestEnt: (SceneEntity, Float)?
            for ent in entities where ent.visible && ent.transform.count >= 15 {
                let center: [Float] = [ent.transform[12], ent.transform[13], ent.transform[14]]
                let sx = sqrt(ent.transform[0] * ent.transform[0] + ent.transform[1] * ent.transform[1] + ent.transform[2] * ent.transform[2])
                let sz = sqrt(ent.transform[8] * ent.transform[8] + ent.transform[9] * ent.transform[9] + ent.transform[10] * ent.transform[10])
                let radius = max(1.8, min(20.0, max(sx, sz) * 0.55))
                if let t = raySphereHit(origin: rayOrigin, dir: rayDir, center: center, radius: radius) {
                    if bestEnt == nil || t < bestEnt!.1 {
                        bestEnt = (ent, t)
                    }
                }
            }
            if let (ent, _) = bestEnt {
                selectedEntityId = ent.id
                inspectorPresented = true
                performAlignmentHaptic()
                showStatusToast("Selected \(ent.name)")
                return false
            }
        }

        // 3. Fallback: trigger eod's built-in inspect.click for retail world geometry.
        if liveStatus?.connected == true {
            Task { try? await client.liveInspectClick(x: pixelX, y: pixelY) }
        }
        return false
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
            showStatusToast("Released Car #\(slot)")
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

    private func cameraRay(u: Float, v: Float, aspect: Float) -> ([Float], [Float]) {
        let ndcX = u * 2.0 - 1.0
        let ndcY = 1.0 - v * 2.0
        let tanHalf = tan(freecamPose.fovDeg * .pi / 360.0)
        let (r, up, f) = freecamPose.basis()
        let dx = f.0 + r.0 * (ndcX * tanHalf * aspect) + up.0 * (ndcY * tanHalf)
        let dy = f.1 + r.1 * (ndcX * tanHalf * aspect) + up.1 * (ndcY * tanHalf)
        let dz = f.2 + r.2 * (ndcX * tanHalf * aspect) + up.2 * (ndcY * tanHalf)
        let len = max(1e-5, sqrt(dx * dx + dy * dy + dz * dz))
        return (freecamPose.pos, [dx / len, dy / len, dz / len])
    }

    private func raySphereHit(origin: [Float], dir: [Float], center: [Float], radius: Float) -> Float? {
        let ocx = origin[0] - center[0]
        let ocy = origin[1] - center[1]
        let ocz = origin[2] - center[2]
        let b = ocx * dir[0] + ocy * dir[1] + ocz * dir[2]
        let c = ocx * ocx + ocy * ocy + ocz * ocz - radius * radius
        let disc = b * b - c
        if disc < 0 { return nil }
        let t = -b - sqrt(disc)
        return t > 0.2 ? t : nil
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
