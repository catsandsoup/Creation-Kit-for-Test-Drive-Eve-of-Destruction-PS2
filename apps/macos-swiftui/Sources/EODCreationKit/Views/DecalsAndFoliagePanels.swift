import SwiftUI

/// Markings on the ground, as in Wreckfest's Terrain Decals panel (`tutorial_decals_add.jpg`):
/// the list, and what the chosen one looks like.
/// ledger: WF2-DECALS-01
struct TerrainDecalsPanelView: View {
    @Bindable var model: StudioAppModel
    @Bindable var tools: EditTools

    var body: some View {
        let decals = model.paths(.decal)
        Form {
            Section("Decals (\(decals.count))") {
                ForEach(decals) { PathRow(model: model, info: $0, image: "sparkles.rectangle.stack") }
                Button("New Decal", systemImage: "plus") { model.startLine(.decal) }
                    .controlSize(.small)
            }
            if let decal = model.chosenPath, decal.path.kind == .decal {
                Section("Geometry") {
                    ValueSlider("Width", decal.widthM, 0.2...30, done: { width in change(decal, ["width_m": width]) })
                    Stepper("Priority: \(decal.priority)", onIncrement: { change(decal, ["priority": decal.priority + 1]) },
                            onDecrement: { change(decal, ["priority": decal.priority - 1]) })
                        .font(.caption.monospacedDigit())
                        .help("Decals with a higher priority lie on top")
                    Toggle("Visible", isOn: Binding(get: { decal.visible }, set: { change(decal, ["visible": $0]) }))
                        .font(.caption)
                }
                Section("Material") { MaterialRow(model: model, key: decal.materialKey) }
                Section {
                    Button("Delete Decal", role: .destructive) { Task { await model.deletePath(decal.path) } }
                        .controlSize(.small)
                }
            } else {
                Section("New Decals") {
                    ValueSlider("Width", $tools.lineWidth, 0.2...30)
                    MaterialRow(model: model, key: tools.lineMaterial)
                }
            }
        }
        .formStyle(.grouped)
    }

    private func change(_ decal: PathInfo, _ fields: [String: any Sendable]) {
        var body = fields
        body["cmd"] = "update_terrain_decal"
        body["decal_id"] = decal.path.id ?? 0
        Task { await model.edit(body) }
    }
}

/// What to plant and how, as in Wreckfest's Foliage Painter. Planting happens on the picture.
/// ledger: WF2-FOLIAGE-01
struct FoliagePaintPanelView: View {
    @Bindable var model: StudioAppModel
    @Bindable var tools: EditTools
    let foliageCount: Int

    var body: some View {
        Form {
            Section("Tool") {
                Picker("Tool", selection: $tools.plants) {
                    ForEach(EditTools.Plants.allCases) { Label($0.title, systemImage: $0.image).tag($0) }
                }
            }
            if tools.plants == .paint { kinds }
            Section("Brush Settings") {
                ValueSlider("Size", $tools.plantSize, 0.5...80)
                if tools.plants == .paint {
                    ValueSlider("Density", $tools.plantDensity, 0.1...20, format: "%.1f")
                    ValueSlider("Steepest Slope", $tools.plantSlope, 5...89, format: "%.0f°")
                    ValueSlider("Smallest", $tools.plantMinScale, 0.1...4, format: "%.2f×")
                    ValueSlider("Largest", $tools.plantMaxScale, 0.1...4, format: "%.2f×")
                }
            }
            Section("Planted") {
                LabeledContent("Plants", value: foliageCount.formatted()).font(.caption.monospacedDigit())
                Button("Remove All", role: .destructive) { Task { await model.edit(["cmd": "clear_foliage"]) } }
                    .controlSize(.small)
                    .disabled(foliageCount == 0)
            }
        }
        .formStyle(.grouped)
    }

    private var kinds: some View {
        Section("Plants to Paint") {
            ForEach(tools.plantKinds) { kind in
                HStack {
                    Text(kind.name).font(.caption).lineLimit(1)
                    Spacer()
                    Button("Remove \(kind.name)", systemImage: "minus.circle") { tools.plantKinds.removeAll { $0 == kind } }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.plain)
                        .foregroundStyle(.secondary)
                }
            }
            if let asset = model.selectedAsset, asset.tab == .objects, !tools.plantKinds.contains(asset) {
                Button("Add \(asset.name)", systemImage: "plus") { tools.plantKinds.append(asset) }
                    .controlSize(.small)
            } else if tools.plantKinds.isEmpty {
                Text("Click a tree, bush or any other object in the Asset Library, then add it here.")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
    }
}
