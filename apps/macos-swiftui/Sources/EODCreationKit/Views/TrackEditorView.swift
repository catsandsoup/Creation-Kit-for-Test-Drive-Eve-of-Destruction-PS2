import SwiftUI

/// ledger: WF2-EDIT-01
struct TrackEditorView: View {
    @Bindable var model: StudioAppModel
    let scene: ActiveSceneSnapshot
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        NavigationSplitView {
            hierarchySidebar
        } detail: {
            VStack(spacing: 0) {
                if let err = model.errorBanner {
                    toastBar(text: err, isError: true) { model.errorBanner = nil }
                } else if let status = model.statusBanner {
                    toastBar(text: status, isError: false) { model.statusBanner = nil }
                }

                viewportCanvas
                    .frame(maxWidth: .infinity, maxHeight: .infinity)

                if model.showAssetDrawer {
                    Divider()
                    AssetLibraryView(model: model) { item in
                        Task { await model.spawnRetailAsset(item) }
                    }
                    .frame(minHeight: 220, idealHeight: 265, maxHeight: 330)
                }
            }
            .inspector(isPresented: $model.inspectorPresented) {
                inspectorPane
                    .inspectorColumnWidth(min: 275, ideal: 305, max: 370)
            }
        }
        .navigationSplitViewStyle(.balanced)
        .navigationTitle(scene.projectName)
        .navigationSubtitle(scene.activeTrackId)
        .toolbar {
            ToolbarItemGroup(placement: .navigation) {
                Button {
                    model.returnToStartScreen()
                } label: {
                    Label("Start Screen", systemImage: "house")
                }
                .help("Return to Start Screen")
            }

            ToolbarItem(placement: .principal) {
                HStack(spacing: 8) {
                    Menu {
                        ForEach(TrackEditMode.allCases) { mode in
                            Button {
                                Task { await model.setTrackEditMode(mode) }
                            } label: {
                                Label(mode.title, systemImage: mode.systemImage)
                            }
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: scene.mode.systemImage)
                                .foregroundStyle(.orange)
                            Text(scene.mode.title)
                                .font(.callout.weight(.medium))
                                .foregroundStyle(.primary)
                        }
                    }
                    .menuStyle(.borderedButton)
                    .fixedSize()

                    if scene.dirty {
                        Text("*")
                            .font(.headline.weight(.bold))
                            .foregroundStyle(.orange)
                            .help("Unsaved changes — Cmd+S to save mode, Cmd+Shift+S to save all")
                    }
                }
            }

            ToolbarItemGroup(placement: .primaryAction) {
                if scene.chaosCount > 0 {
                    Button {
                        Task { await model.cleanChaos() }
                    } label: {
                        Label("Clean Chaos (\(scene.chaosCount))", systemImage: "sparkles")
                            .monospacedDigit()
                    }
                    .tint(.orange)
                    .help("Remove all temporary Chaos layer entities (1-step Undoable)")
                }

                Button {
                    Task { await model.undo() }
                } label: {
                    Label("Undo", systemImage: "arrow.uturn.backward")
                }
                .disabled(!scene.canUndo)
                .help("Undo (Cmd+Z)")

                Button {
                    Task { await model.redo() }
                } label: {
                    Label("Redo", systemImage: "arrow.uturn.forward")
                }
                .disabled(!scene.canRedo)
                .help("Redo (Cmd+Shift+Z)")

                Button {
                    Task { await model.saveCurrentMode() }
                } label: {
                    Label("Save", systemImage: "square.and.arrow.down")
                }
                .help("Save current mode (Cmd+S)")

                Button {
                    withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) {
                        model.showAssetDrawer.toggle()
                    }
                } label: {
                    Label("Asset Library", systemImage: "square.grid.2x2")
                }
                .help("Toggle Asset Library drawer")

                Button {
                    withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) {
                        model.inspectorPresented.toggle()
                    }
                } label: {
                    Label("Inspector", systemImage: "sidebar.right")
                }
                .keyboardShortcut("i", modifiers: [.command, .option])
                .help("Toggle Inspector (Cmd+Option+I)")
            }
        }
    }

    private var hierarchySidebar: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 8) {
                Text("Scene Hierarchy")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)

                Picker("Place Layer", selection: $model.placementLayer) {
                    Text("Permanent").tag(EntityLayer.permanent)
                    Text("Chaos").tag(EntityLayer.chaos)
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .controlSize(.small)
                .help("Layer used when placing new assets from the Asset Library")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)

            Divider()

            List(selection: $model.selectedEntityId) {
                Section("Entities (\(scene.entities.count))") {
                    if scene.entities.isEmpty {
                        Text("Place props from the Asset Library below or add an invisible barrier.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        ForEach(scene.entities) { entity in
                            hierarchyRow(entity)
                                .tag(entity.id)
                                .contextMenu { entityContextMenu(entity) }
                        }
                    }
                }
            }
            .listStyle(.sidebar)
            .tint(.orange)
            .onChange(of: model.selectedEntityId) { _, newId in
                if newId != nil {
                    withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) {
                        model.inspectorPresented = true
                    }
                }
            }

            Divider()

            HStack(spacing: 8) {
                Button {
                    Task { await model.spawnBarrier(kind: .invisibleTrackBarrier) }
                } label: {
                    Label("Track Barrier", systemImage: "shield.lefthalf.filled")
                        .font(.caption)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)

                Button {
                    Task { await model.spawnBarrier(kind: .invisibleHeightBarrier) }
                } label: {
                    Label("Height Barrier", systemImage: "arrow.up.to.line.compact")
                        .font(.caption)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
            .padding(10)
        }
        .navigationSplitViewColumnWidth(min: 245, ideal: 270, max: 330)
    }

    private func hierarchyRow(_ entity: SceneEntity) -> some View {
        HStack(spacing: 6) {
            Image(systemName: entity.kind.systemImage)
                .font(.caption)
                .foregroundStyle(entity.layer == .chaos ? .orange : .secondary)

            Text(entity.name)
                .font(.caption)
                .lineLimit(1)
                .foregroundStyle(entity.visible ? .primary : .secondary)

            Spacer(minLength: 4)

            if entity.layer == .chaos {
                Text("CHAOS")
                    .font(.system(size: 9, weight: .semibold))
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1)
                    .background(.orange.opacity(0.2), in: Capsule())
                    .foregroundStyle(.orange)
            }

            Button {
                Task { await model.updateEntityMeta(entityId: entity.id, visible: !entity.visible) }
            } label: {
                Image(systemName: entity.visible ? "eye" : "eye.slash")
                    .font(.caption2)
                    .foregroundStyle(entity.visible ? .secondary : .tertiary)
            }
            .buttonStyle(.plain)
            .help(entity.visible ? "Hide entity" : "Show entity")

            Button {
                Task { await model.updateEntityMeta(entityId: entity.id, frozen: !entity.frozen) }
            } label: {
                Image(systemName: entity.frozen ? "lock.fill" : "lock.open")
                    .font(.caption2)
                    .foregroundStyle(entity.frozen ? Color.orange : Color.secondary.opacity(0.45))
            }
            .buttonStyle(.plain)
            .help(entity.frozen ? "Unfreeze entity" : "Freeze entity")
        }
    }

    @ViewBuilder
    private func entityContextMenu(_ entity: SceneEntity) -> some View {
        Button("Duplicate") {
            Task { await model.duplicateEntity(entity.id) }
        }
        Button(entity.frozen ? "Unfreeze" : "Freeze") {
            Task { await model.updateEntityMeta(entityId: entity.id, frozen: !entity.frozen) }
        }
        Button(entity.visible ? "Hide" : "Show") {
            Task { await model.updateEntityMeta(entityId: entity.id, visible: !entity.visible) }
        }
        Divider()
        if entity.layer == .chaos {
            Button("Freeze Chaos into Permanent Track") {
                Task { await model.updateEntityMeta(entityId: entity.id, layer: .permanent) }
            }
        } else {
            Button("Move to Chaos Layer") {
                Task { await model.updateEntityMeta(entityId: entity.id, layer: .chaos) }
            }
        }
        Divider()
        Button("Delete", role: .destructive) {
            Task { await model.deleteEntity(entity.id) }
        }
        .disabled(entity.frozen)
    }

    private var viewportCanvas: some View {
        ZStack {
            LinearGradient(
                colors: [Color(white: 0.09), Color(white: 0.13)],
                startPoint: .top,
                endPoint: .bottom
            )

            Canvas { ctx, size in
                let step: CGFloat = 32
                var path = Path()
                var x: CGFloat = 0
                while x <= size.width {
                    path.move(to: CGPoint(x: x, y: 0))
                    path.addLine(to: CGPoint(x: x, y: size.height))
                    x += step
                }
                var y: CGFloat = 0
                while y <= size.height {
                    path.move(to: CGPoint(x: 0, y: y))
                    path.addLine(to: CGPoint(x: size.width, y: y))
                    y += step
                }
                ctx.stroke(path, with: .color(.white.opacity(0.045)), lineWidth: 1)
            }

            VStack {
                HStack {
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
                        Text("·")
                            .foregroundStyle(.secondary)
                        Text("\(scene.chaosCount) Chaos")
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(scene.chaosCount > 0 ? .orange : .secondary)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .background(.ultraThinMaterial, in: Capsule())
                    .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
                }
                .padding(14)

                Spacer()

                VStack(spacing: 6) {
                    Image(systemName: "view.3d")
                        .font(.system(size: 30, weight: .light))
                        .foregroundStyle(.secondary)
                    Text("Live Metal Viewport Host Ready")
                        .font(.headline)
                    Text("Next slice (EOD-LIVE-01) attaches eod-recomp's MoltenVK IOSurface live feed here.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 14)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .strokeBorder(.quaternary, lineWidth: 1)
                )

                Spacer()
            }
        }
    }

    @ViewBuilder
    private var inspectorPane: some View {
        if let entity = model.selectedEntity {
            EntityInspectorView(model: model, entity: entity)
        } else {
            ContentUnavailableView(
                "No Entity Selected",
                systemImage: "cube.transparent",
                description: Text("Select an entity in the Scene Hierarchy to edit its layer and full affine transform.")
            )
        }
    }

    private func toastBar(text: String, isError: Bool, dismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            Image(systemName: isError ? "exclamationmark.octagon.fill" : "checkmark.circle.fill")
                .foregroundStyle(isError ? .red : .green)
            Text(text)
                .font(.caption)
                .lineLimit(2)
            Spacer()
            Button(action: dismiss) {
                Image(systemName: "xmark").font(.caption2)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(.ultraThinMaterial)
    }
}
