import SwiftUI

/// The list of everything on the track. It follows what is selected in the picture, and the picture
/// follows it.
/// ledger: WF2-EDIT-01
struct SceneHierarchyView: View {
    @Bindable var model: StudioAppModel
    let scene: ActiveSceneSnapshot
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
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

            ScrollViewReader { list in
                List(selection: $model.selectedEntityId) {
                    let splines = model.paths(.spline)
                    if !splines.isEmpty {
                        Section("Splines (\(splines.count))") {
                            ForEach(splines) { PathRow(model: model, info: $0, image: "scribble.variable") }
                        }
                    }
                    Section("Entities (\(scene.entities.count))") {
                        if scene.entities.isEmpty {
                            Text("Place props from the Asset Library below or add an invisible barrier.")
                                .font(.caption)
                                .lineLimit(nil)
                                .fixedSize(horizontal: false, vertical: true)
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(scene.entities) { entity in
                                row(entity)
                                    .tag(entity.id)
                                    .contextMenu { menu(entity) }
                            }
                        }
                    }
                }
                .listStyle(.sidebar)
                .tint(.orange)
                .onChange(of: model.selectedEntityId) { _, id in
                    guard let id else { return }
                    // Only as far as needed: a row that is already visible stays where it is.
                    withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) { list.scrollTo(id) }
                }
            }

            Divider()

            HStack(spacing: 8) {
                barrierButton("Track Barrier", "shield.lefthalf.filled", .invisibleTrackBarrier)
                barrierButton("Height Barrier", "arrow.up.to.line.compact", .invisibleHeightBarrier)
            }
            .fixedSize()
            .padding(.horizontal, 10)
            .padding(.top, 10)
            Button {
                Task {
                    if scene.mode != .sceneEdit { await model.setTrackEditMode(.sceneEdit) }
                    model.startLine(.spline)
                }
            } label: {
                Label("Create Spline", systemImage: "scribble.variable").font(.caption)
            }
            .buttonStyle(.bordered)
            .controlSize(.small)
            .padding(.vertical, 8)
            .help("Draw a line on the ground for a road or a row of objects")
        }
        .navigationSplitViewColumnWidth(min: 245, ideal: 270, max: 330)
    }

    private func barrierButton(_ title: String, _ image: String, _ kind: EntityKind) -> some View {
        Button {
            Task { await model.spawnBarrier(kind: kind) }
        } label: {
            Label(title, systemImage: image).font(.caption)
        }
        .buttonStyle(.bordered)
        .controlSize(.small)
    }

    private func row(_ entity: SceneEntity) -> some View {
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
    private func menu(_ entity: SceneEntity) -> some View {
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
}
