import SwiftUI

/// ledger: WF2-EDIT-01
struct TrackEditorView: View {
    @Bindable var model: StudioAppModel
    let scene: ActiveSceneSnapshot
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showLobbyPopover: Bool = false
    @State private var showAIPopover: Bool = false
    @State private var showAISidePane: Bool = false
    @State private var aiProvider: AIAgentProviderChoice = .antigravity

    var body: some View {
        NavigationSplitView {
            hierarchySidebar
        } detail: {
            HStack(spacing: 0) {
                VStack(spacing: 0) {
                    ViewportTabBar(model: model)
                    Divider()
                    ViewportOverlayView(model: model, scene: scene)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        // Over the picture, so a message never moves what the cursor is pointing at.
                        .overlay(alignment: .bottom) { toast.padding(.bottom, 44) }

                    if model.showAssetDrawer {
                        Divider()
                        AssetLibraryView(model: model) { item in
                            Task { await model.placeAsset(item) }
                        }
                        .frame(minHeight: 220, idealHeight: 265, maxHeight: 330)
                    }
                }

                if showAISidePane {
                    Divider()
                    AIAssistantSidePane(
                        model: model,
                        provider: $aiProvider,
                        isPresented: $showAISidePane
                    )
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
        .onAppear {
            model.startLivePolling()
            Task { await model.connectOrLaunchLiveEod() }
        }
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
                    showLobbyPopover.toggle()
                } label: {
                    Label("Director Lobby", systemImage: "person.2.wave.2")
                }
                .popover(isPresented: $showLobbyPopover, arrowEdge: .bottom) {
                    LobbyPopoverView(model: model, chaosCount: scene.chaosCount)
                }
                .help("Host live Director-vs-Driver Lobby")

                Button {
                    showAIPopover.toggle()
                } label: {
                    Label("AI Assistant", systemImage: "sparkles")
                }
                .popover(isPresented: $showAIPopover, arrowEdge: .bottom) {
                    AIQuickPromptPopover(
                        model: model,
                        provider: $aiProvider,
                        showSidePane: $showAISidePane
                    )
                }
                .help("AI Track Assistant (Antigravity / Claude / Codex)")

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

    @ViewBuilder
    private var inspectorPane: some View {
        if scene.mode == .terrainPaint, let terrain = scene.terrain {
            TerrainPaintPanelView(model: model, terrain: terrain)
        } else if scene.mode == .terrainDecals {
            TerrainDecalsPanelView(model: model, decalCount: scene.decalCount ?? 0)
        } else if scene.mode == .foliagePaint {
            FoliagePaintPanelView(model: model, foliageCount: scene.foliageCount ?? 0)
        } else if scene.mode == .navigation {
            NavigationPanelView(model: model, scene: scene)
        } else if let entity = model.selectedEntity {
            EntityInspectorView(model: model, entity: entity)
        } else {
            ContentUnavailableView(
                "No Entity Selected",
                systemImage: "cube.transparent",
                description: Text("Select an entity in the Scene Hierarchy to edit its layer and full affine transform.")
            )
        }
    }

    @ViewBuilder
    private var toast: some View {
        if let err = model.errorBanner {
            toastBar(text: err, isError: true) { model.errorBanner = nil }
        } else if let status = model.statusBanner {
            toastBar(text: status, isError: false) { model.statusBanner = nil }
        }
    }

    private func toastBar(text: String, isError: Bool, dismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            Image(systemName: isError ? "exclamationmark.octagon.fill" : "checkmark.circle.fill")
                .foregroundStyle(isError ? .red : .green)
            Text(text)
                .font(.caption)
                .lineLimit(3)
            Button(action: dismiss) {
                Image(systemName: "xmark").font(.caption2)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .frame(maxWidth: 520)
    }
}
