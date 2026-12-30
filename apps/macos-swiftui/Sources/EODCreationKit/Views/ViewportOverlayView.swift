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
                cameraAspect: model.viewportAspect,
                buildOverlay: { pose, aspect in
                    model.buildLockstepOverlay(pose: pose, aspect: aspect)
                },
                onOverlayFrame: { frame in
                    model.overlayFrame = frame
                },
                callbacks: makeInputCallbacks(),
                onPictureScale: { scale in
                    model.pictureScale = scale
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
                                x: (0.5 + (CGFloat(label.u) - 0.5) * CGFloat(model.pictureScale.x)) * geo.size.width,
                                y: (0.5 + (CGFloat(label.v) - 0.5) * CGFloat(model.pictureScale.y)) * geo.size.height
                            )
                    }
                }
                .allowsHitTesting(false)
            }

            VStack(spacing: 8) {
                topHudBar

                if !isDrive {
                    if scene.mode == .sceneEdit {
                        SceneViewToolbarPill(model: model, viewport: scene.viewport)
                    } else {
                        ModeToolsPill(model: model, tools: model.tools, mode: scene.mode)
                    }
                }

                if isCrashed {
                    crashRecoveryBanner(live: live)
                }

                Spacer()

                if !isConnected && (live?.processRunning ?? false) {
                    HStack(spacing: 10) {
                        ProgressView().controlSize(.small)
                        Text("Starting the game…")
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
        }
        .onChange(of: model.selectedEntityId) { _, _ in
            if model.selectedEntityId != nil, scene.mode == .sceneEdit { model.tools.forgetLine() }
            model.pointer.send(.select(model.selectedEntityId))
            Task { await model.refreshOverlayFrame() }
        }
        .onChange(of: model.toolKey) { _, _ in model.applyTool() }
        .onChange(of: scene.entities) { _, _ in
            Task { await model.refreshOverlayFrame() }
        }
    }

    private func computeOverlayRevision(scene: ActiveSceneSnapshot, selectedId: UInt64?) -> Int {
        var hasher = Hasher()
        hasher.combine(selectedId)
        hasher.combine(model.dragTick)
        hasher.combine(model.hotHandle)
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
        cb.onPointer = { step in model.pointer.send(step) }
        cb.onClearSelection = { if !model.cancelLibraryDrag(), !model.escapeLine() { model.selectedEntityId = nil } }
        cb.orbitPivot = { pose in model.cameraPivot(pose) }
        cb.onToggleF4 = { Task { await model.toggleF4DriveMode() } }
        cb.onSelectTool = { tool in Task { await model.setViewportTool(tool) } }
        cb.onToggleGizmoSpace = { Task { await model.toggleGizmoSpace() } }
        cb.onToggleSnapping = { Task { await model.toggleSnapping() } }
        cb.onDropToGround = { align in Task { await model.dropSelectedToGround(alignNormal: align) } }
        cb.onFocusSelected = { Task { await model.focusSelectedEntity() } }
        cb.onHideSelected = { Task { await model.hideOrShowSelected() } }
        cb.onDeleteSelected = { Task { await model.deleteSelected() } }
        cb.onFinishDrawing = { model.finishDrawing() }
        cb.onBrushWheel = { clicks, density in
            model.activeScene.map { model.tools.turnWheel(clicks, density: density, mode: $0.mode) } ?? false
        }
        cb.onCameraPoseChanged = { pose in model.streamFreecamPose(pose) }
        cb.onDriveKeysChanged = { focused, vks in model.sendDriveInput(focused: focused, vkKeys: vks) }
        cb.onFocusChanged = { focused in model.viewportFocused = focused }
        return cb
    }

    private var topHudBar: some View {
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

            Spacer()

            HStack(spacing: 10) {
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
                    ? "WASD or arrows drive · Space brakes · F4 returns to the Scene View"
                    : model.tools.hint(for: scene.mode)
            )
            .font(.caption2)
            .foregroundStyle(.secondary)
            if !isDrive, let name = model.hoveredName {
                Text(name).font(.caption2.weight(.semibold))
            }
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
            Button("Restart Game") {
                Task { await model.relaunchAndResyncLiveEod() }
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)

            if let tail = live?.stderrTail, !tail.isEmpty {
                Button("Copy Error Log") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(tail.joined(separator: "\n"), forType: .string)
                    model.showStatusToast("Copied the error log")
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
            Text("The Game Is Not Running")
                .font(.headline)
            Text(live?.lastError ?? "Start it to see your track and edit it in the running game.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
            Button {
                Task { await model.connectOrLaunchLiveEod() }
            } label: {
                Label(
                    model.isLaunchingLive ? "Starting…" : "Start Game",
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
