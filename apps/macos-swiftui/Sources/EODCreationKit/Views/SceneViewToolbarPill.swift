import SwiftUI

/// Floating translucent Apple HIG Scene View toolbar pill mirroring WF2 `scene_view_toolbar.jpg`
/// (`Q/W/E/R`, Skew, Ruler, `X` World/Local, `K` Snapping, `G` Drop-to-Ground, Display & Projection).
/// ledger: WF2-VIEW-01
struct SceneViewToolbarPill: View {
    @Bindable var model: StudioAppModel
    let viewport: ViewportToolState
    @State private var showSnapPopover = false

    var body: some View {
        HStack(spacing: 6) {
            toolGroup
            Divider().frame(height: 18)
            gizmoSpaceMenu
            snappingControl
            dropAndForgeGroup
            Divider().frame(height: 18)
            viewOptionsGroup
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(.ultraThinMaterial, in: Capsule())
        .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
        .shadow(color: .black.opacity(0.28), radius: 8, y: 3)
    }

    private var toolGroup: some View {
        HStack(spacing: 2) {
            ForEach(ViewportTool.allCases) { tool in
                let active = viewport.tool == tool
                Button {
                    Task { await model.setViewportTool(tool) }
                } label: {
                    Image(systemName: tool.systemImage)
                        .font(.system(size: 12, weight: active ? .semibold : .regular))
                        .foregroundStyle(active ? Color.white : Color.primary)
                        .frame(width: 26, height: 24)
                        .background(
                            active ? AnyShapeStyle(.orange) : AnyShapeStyle(.clear),
                            in: RoundedRectangle(cornerRadius: 6, style: .continuous)
                        )
                }
                .buttonStyle(.plain)
                .help("\(tool.title) (\(tool.shortcutHint))")
                .accessibilityLabel("\(tool.title) tool")
            }
        }
    }

    private var gizmoSpaceMenu: some View {
        Menu {
            ForEach(GizmoSpace.allCases) { space in
                Button {
                    Task { await model.setGizmoSpace(space) }
                } label: {
                    Label(space.title, systemImage: space.systemImage)
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: viewport.gizmoSpace.systemImage)
                    .font(.caption)
                Text(viewport.gizmoSpace.title)
                    .font(.caption.weight(.medium))
            }
            .padding(.horizontal, 7)
            .padding(.vertical, 4)
        }
        .menuStyle(.borderlessButton)
        .fixedSize()
        .help("Gizmo Space: World / Local (X)")
    }

    private var snappingControl: some View {
        HStack(spacing: 2) {
            Button {
                Task { await model.toggleSnapping() }
            } label: {
                Image(systemName: "magnet")
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(viewport.snapping.enabled ? Color.orange : Color.primary)
                    .frame(width: 24, height: 24)
            }
            .buttonStyle(.plain)
            .help("Toggle Snapping (K)")
            .accessibilityLabel("Toggle Snapping")

            Button {
                showSnapPopover.toggle()
            } label: {
                Image(systemName: "chevron.down")
                    .font(.system(size: 9, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 14, height: 24)
            }
            .buttonStyle(.plain)
            .popover(isPresented: $showSnapPopover, arrowEdge: .bottom) {
                snappingPopover
            }
            .help("Snapping Increments & Forge Piece Snap")
        }
    }

    private var snappingPopover: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Snapping")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)

            Toggle("Enable Grid Snapping (K)", isOn: Binding(
                get: { viewport.snapping.enabled },
                set: { val in Task { await model.updateSnapping(enabled: val) } }
            ))
            .toggleStyle(.checkbox)

            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 6) {
                GridRow {
                    Text("Move").font(.caption)
                    Text(String(format: "%.2f m", viewport.snapping.moveStep.first ?? 1.0))
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                GridRow {
                    Text("Rotate").font(.caption)
                    Text(String(format: "%.1f°", viewport.snapping.rotateDeg))
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                GridRow {
                    Text("Scale").font(.caption)
                    Text(String(format: "%.2f", viewport.snapping.scaleStep.first ?? 1.0))
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }

            Divider()

            Toggle("Forge Piece Snap (1.5 m)", isOn: Binding(
                get: { viewport.snapping.forgeSnap },
                set: { val in Task { await model.updateSnapping(forgeSnap: val) } }
            ))
            .toggleStyle(.checkbox)
        }
        .padding(14)
        .frame(width: 225)
    }

    private var dropAndForgeGroup: some View {
        HStack(spacing: 4) {
            Button {
                Task { await model.dropSelectedToGround(alignNormal: false) }
            } label: {
                Image(systemName: "arrow.down.to.line")
                    .font(.system(size: 12))
                    .frame(width: 24, height: 24)
            }
            .buttonStyle(.plain)
            .disabled(model.selectedEntityId == nil)
            .help("Drop to Ground (G) · Alt+G aligns to surface")
            .accessibilityLabel("Drop to Ground")

            if model.overlayFrame.forgeSnapTargetId != nil {
                Button {
                    Task { await model.forgeSnapSelectedToNearest() }
                } label: {
                    Label("Snap", systemImage: "link")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.cyan)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(.cyan.opacity(0.18), in: Capsule())
                }
                .buttonStyle(.plain)
                .help("Snap selected entity to nearby Forge piece")
            }

            if !viewport.ruler.points.isEmpty {
                Button {
                    Task { await model.clearRuler() }
                } label: {
                    Label("Clear Ruler", systemImage: "xmark.circle")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .help("Clear 3D Ruler measurement points")
            }
        }
    }

    private var viewOptionsGroup: some View {
        HStack(spacing: 4) {
            Button {
                Task { await model.toggleSelectionDisplay() }
            } label: {
                Image(systemName: viewport.selectionDisplay == .full ? "eye" : "eye.slash")
                    .font(.system(size: 12))
                    .foregroundStyle(viewport.selectionDisplay == .full ? Color.primary : Color.orange)
                    .frame(width: 24, height: 24)
            }
            .buttonStyle(.plain)
            .help("Selection Display: Full / None (H)")
            .accessibilityLabel("Toggle Selection Display")

            Menu {
                ForEach(ViewportProjection.allCases) { proj in
                    Button {
                        Task { await model.setViewportDisplay(projection: proj) }
                    } label: {
                        Text(proj.title)
                    }
                }
            } label: {
                Image(systemName: viewport.projection == .perspective ? "video" : "cube")
                    .font(.system(size: 12))
                    .frame(width: 24, height: 24)
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            .help("Projection: \(viewport.projection.title)")
        }
    }
}
