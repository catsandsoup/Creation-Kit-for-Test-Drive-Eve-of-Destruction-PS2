import SwiftUI

/// The chosen spline: a road, or a guide along which objects are placed.
/// ledger: WF2-SPLINE-01
struct SplinePanelView: View {
    @Bindable var model: StudioAppModel
    @Bindable var tools: EditTools
    let spline: PathInfo
    @State private var spacing: Float = 6
    @State private var offset: Float = 0

    var body: some View {
        Form {
            Section(spline.name) {
                LabeledContent("Length", value: String(format: "%.1f m, %d points", spline.lengthM, spline.points))
                    .monospacedDigit()
                Toggle("Closed", isOn: Binding(get: { spline.closed }, set: { closed in
                    Task { await model.editPath(spline.path, ["edit": "set_closed", "closed": closed]) }
                }))
                Button(tools.drawing ? "Stop Drawing" : "Add Points", systemImage: "pencil.and.outline") {
                    tools.drawing.toggle()
                    InteractiveMetalView.takeKeys()
                }
                .controlSize(.small)
            }
            Section("Road") {
                Toggle("Road Surface", isOn: Binding(get: { spline.road }, set: { road in
                    Task { await model.setRoad(spline, road: road) }
                }))
                ValueSlider("Width", spline.widthM, 0.5...60, done: { width in
                    Task { await model.editPath(spline.path, ["edit": "set_width", "width_m": width]) }
                })
                if spline.road { MaterialRow(model: model, key: spline.materialKey) }
                Picker("Ground", selection: Binding(get: { spline.conformation ?? .cutAndFill }, set: { shape in
                    Task { await model.setRoad(spline, shape: shape) }
                })) {
                    ForEach(RoadShape.allCases) { Text($0.title).tag($0) }
                }
                Button("Fit Ground to Road") {
                    Task { await model.runOnGround("fit_ground", ["spline_id": spline.path.id ?? 0]) }
                }
                .controlSize(.small)
                .disabled(spline.conformation == .bridge || spline.points < 2)
            }
            Section("Object Placer") {
                ValueSlider("Spacing", $spacing, 0.5...50)
                ValueSlider("Side Offset", $offset, -40...40)
                if let asset = model.selectedAsset, asset.tab == .objects {
                    Button("Place \(asset.name) Along the Spline") { Task { await place(asset) } }
                        .controlSize(.small)
                        .disabled(spline.points < 2)
                } else {
                    Text("Choose an object in the Asset Library to place it along this spline.")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            Section {
                Button("Delete Spline", role: .destructive) { Task { await model.deletePath(spline.path) } }
                    .controlSize(.small)
            }
        }
        .font(.caption)
        .formStyle(.grouped)
    }

    private func place(_ asset: AssetSearchItem) async {
        await model.runOnGround("place_along", [
            "spline_id": spline.path.id ?? 0, "asset_key": asset.key, "spacing_m": spacing,
            "lateral_offset_m": offset, "layer": model.placementLayer.rawValue
        ])
    }
}
