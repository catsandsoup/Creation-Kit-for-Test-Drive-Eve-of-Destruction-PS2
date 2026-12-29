import AppKit
import SwiftUI

/// ledger: WF2-VIEW-01
struct ViewportOverlayView: View {
    @Bindable var model: StudioAppModel
    let scene: ActiveSceneSnapshot

    var body: some View {
        let live = model.liveStatus
        let isConnected = live?.connected ?? false
        let isCrashed = live?.crashed ?? false
        let isDrive = live?.simMode == .drive

        let overlayRev = computeOverlayRevision(scene: scene, selectedId: model.selectedEntityId)

        GeometryReader { viewportGeo in
        ZStack {
            LiveMetalViewportView(
                iosurfaceId: live?.surface.iosurfaceId,
                frameStreamPath: live?.surface.frameStreamPath,
                connected: isConnected,
                isDriveMode: isDrive,
                sceneRevision: overlayRev,
                cameraSyncToken: model.cameraSyncToken,
                syncedCameraPose: model.freecamPose,
                buildOverlay: { pose, aspect in
                    model.buildLockstepOverlay(pose: pose, aspect: aspect)
                },
                onOverlayFrame: { frame in
                    model.overlayFrame = frame
                },
                callbacks: makeInputCallbacks(),
                onAspectChanged: { aspect in
                    model.viewportAspect = aspect
                }
            )

            // Projected 3D Ruler & Forge Snap labels (only in Scene View).
            if !isDrive && !model.overlayFrame.labels.isEmpty {
                GeometryReader { geo in
                    ForEach(model.overlayFrame.labels) { label in
                        Text(label.text)
                            .font(.caption2.monospacedDigit().weight(.semibold))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(.ultraThinMaterial, in: Capsule())
                            .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
                            .position(
                                x: CGFloat(label.u) * geo.size.width,
                                y: CGFloat(label.v) * geo.size.height
                            )
                    }
                }
                .allowsHitTesting(false)
            }

            VStack(spacing: 8) {
                topHudBar(live: live, isConnected: isConnected)

                if !isDrive {
                    SceneViewToolbarPill(model: model, viewport: scene.viewport)
                }

                if isCrashed {
                    crashRecoveryBanner(live: live)
                }

                Spacer()

                if !isConnected && (live?.processRunning ?? false) {
                    HStack(spacing: 10) {
                        ProgressView().controlSize(.small)
                        Text("Starting live Eve of Destruction viewport...")
                            .font(.caption.weight(.medium))
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(.ultraThinMaterial, in: Capsule())
                    .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
                } else if !isConnected && !isCrashed {
                    offlineCard(live: live)
                }

                Spacer()

                bottomControlsHint(isDrive: isDrive)
            }
        }
        .dropDestination(for: String.self) { keys, location in
            guard !isDrive, let key = keys.first,
                  viewportGeo.size.width > 1, viewportGeo.size.height > 1 else {
                return false
            }
            let u = Float(location.x / viewportGeo.size.width)
            let v = Float(location.y / viewportGeo.size.height)
            Task { await model.dropAssetByKey(key, atNormalized: u, v: v) }
            return true
        }
        }
        .onChange(of: model.selectedEntityId) { _, _ in
            Task { await model.refreshOverlayFrame() }
        }
        .onChange(of: scene.entities) { _, _ in
            Task { await model.refreshOverlayFrame() }
        }
    }

    private func computeOverlayRevision(scene: ActiveSceneSnapshot, selectedId: UInt64?) -> Int {
        var hasher = Hasher()
        hasher.combine(selectedId)
        hasher.combine(scene.viewport.tool.rawValue)
        hasher.combine(scene.viewport.gizmoSpace.rawValue)
        hasher.combine(scene.viewport.selectionDisplay.rawValue)
        hasher.combine(scene.viewport.snapping.forgeSnap)
        hasher.combine(scene.viewport.ruler.points.count)
        hasher.combine(scene.entities.count)
        if let sel = selectedId, let ent = scene.entities.first(where: { $0.id == sel }) {
            hasher.combine(ent.frozen)
            hasher.combine(ent.transform)
        }
        return hasher.finalize()
    }

    private func makeInputCallbacks() -> InteractiveMetalView.Callbacks {
        var cb = InteractiveMetalView.Callbacks()
        cb.isDriveMode = { model.liveStatus?.simMode == .drive }
        cb.isRulerTool = { scene.viewport.tool == .ruler }
        cb.activeTool = { scene.viewport.tool }
        cb.orbitPivot = {
            if let ent = model.selectedEntity, ent.transform.count >= 15 {
                return [ent.transform[12], ent.transform[13], ent.transform[14]]
            }
            return [0, 0, 0]
        }
        cb.onToggleF4 = { Task { await model.toggleF4DriveMode() } }
        cb.onSelectTool = { tool in Task { await model.setViewportTool(tool) } }
        cb.onToggleGizmoSpace = { Task { await model.toggleGizmoSpace() } }
        cb.onToggleSnapping = { Task { await model.toggleSnapping() } }
        cb.onDropToGround = { align in Task { await model.dropSelectedToGround(alignNormal: align) } }
        cb.onFocusSelected = { model.focusSelectedEntity() }
        cb.onGizmoDragDelta = { dx, dy, commit in model.applyViewportGizmoDrag(dx: dx, dy: dy, commit: commit) }
        cb.onLeftClickPick = { u, v, px, py in
            model.pickOrGrabAtViewport(u: u, v: v, pixelX: px, pixelY: py)
        }
        cb.onToggleSelectionDisplay = { Task { await model.toggleSelectionDisplay() } }
        cb.onRulerClickWorld = { pt in Task { await model.addRulerPoint(pt) } }
        cb.onCameraPoseChanged = { pose in model.streamFreecamPose(pose) }
        cb.onDriveKeysChanged = { focused, vks in model.sendDriveInput(focused: focused, vkKeys: vks) }
        cb.onFocusChanged = { focused in model.viewportFocused = focused }
        return cb
    }

    private func topHudBar(live: LiveSessionStatus?, isConnected: Bool) -> some View {
        HStack(spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: scene.mode.systemImage)
                    .foregroundStyle(.orange)
                Text(scene.mode.title)
                    .font(.caption.weight(.semibold))
                if scene.dirty {
                    Text("Unsaved *")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.orange)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(.ultraThinMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))

            if isConnected, let simMode = live?.simMode {
                Button {
                    Task { await model.toggleF4DriveMode() }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: simMode.systemImage)
                            .foregroundStyle(simMode == .drive ? .green : .orange)
                        Text(simMode.title)
                            .font(.caption.weight(.medium))
                        Text("F4")
                            .font(.caption2.monospaced())
                            .foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 11)
                    .padding(.vertical, 5)
                    .background(.ultraThinMaterial, in: Capsule())
                    .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .help("Toggle Scene View / Game View Drive (F4)")
            }

            Spacer()

            HStack(spacing: 10) {
                if isConnected, let live {
                    Circle().fill(.green).frame(width: 7, height: 7)
                    Text(String(format: "%.0f FPS · %@", live.fps, live.rendererBackend))
                        .font(.caption.monospacedDigit())
                    if let sync = model.lastDeltaSync, sync.appliedCount > 0 {
                        Text("·").foregroundStyle(.secondary)
                        Text(
                            sync.engineDeltaSupported
                                ? String(format: "Δ %.1f ms", sync.elapsedMs)
                                : "Δ Journaled"
                        )
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(sync.engineDeltaSupported ? .green : .orange)
                    }
                }
                Text("\(scene.permanentCount) Permanent")
                    .font(.caption.monospacedDigit())
                Text("·").foregroundStyle(.secondary)
                Text("\(scene.chaosCount) Chaos")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(scene.chaosCount > 0 ? .orange : .secondary)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(.ultraThinMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
        }
        .padding(.horizontal, 14)
        .padding(.top, 12)
    }

    private func bottomControlsHint(isDrive: Bool) -> some View {
        HStack(spacing: 8) {
            Circle()
                .fill(model.viewportFocused ? (isDrive ? Color.green : Color.orange) : Color.secondary.opacity(0.4))
                .frame(width: 6, height: 6)
            Text(
                isDrive
                    ? "Game View (Drive): WASD / Arrows steer & throttle · Space brake · F4 return to Scene View"
                    : "Scene View: RMB+WASD/Q/E fly · Option+2-finger orbit · Shift+2-finger pan · Pinch dolly · Q/W/E/R/X/K/G · F4 Drive"
            )
            .font(.caption2)
            .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 5)
        .background(.ultraThinMaterial, in: Capsule())
        .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
        .padding(.bottom, 10)
        .allowsHitTesting(false)
    }

    private func crashRecoveryBanner(live: LiveSessionStatus?) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
            Text(live?.lastError ?? "Game exited unexpectedly — your track edits are safe.")
                .font(.caption.weight(.medium))
                .lineLimit(2)
            Button("Relaunch & Re-sync") {
                Task { await model.relaunchAndResyncLiveEod() }
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)

            if let tail = live?.stderrTail, !tail.isEmpty {
                Button("Copy Error Log") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(tail.joined(separator: "\n"), forType: .string)
                    model.showStatusToast("Copied eod error log to clipboard")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(.orange.opacity(0.5), lineWidth: 1)
        )
        .padding(.horizontal, 16)
    }

    private func offlineCard(live: LiveSessionStatus?) -> some View {
        VStack(spacing: 10) {
            Image(systemName: "view.3d")
                .font(.system(size: 30, weight: .light))
                .foregroundStyle(.orange)
            Text("Live EOD Viewport Offline")
                .font(.headline)
            Text(live?.lastError ?? "Connect to eod-recomp on 127.0.0.1:47777 for live Metal viewport streaming.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
            Button {
                Task { await model.connectOrLaunchLiveEod() }
            } label: {
                Label(
                    model.isLaunchingLive ? "Starting eod..." : "Retry Launch Live eod",
                    systemImage: "play.fill"
                )
            }
            .buttonStyle(.borderedProminent)
            .disabled(model.isLaunchingLive)
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 18)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(.quaternary, lineWidth: 1)
        )
    }
}
