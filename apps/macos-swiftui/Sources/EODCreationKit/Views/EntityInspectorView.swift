import SwiftUI

/// ledger: WF2-EDIT-01
struct EntityInspectorView: View {
    @Bindable var model: StudioAppModel
    let entity: SceneEntity

    @State private var nameText: String = ""
    @State private var trs: AffineTRS = AffineTRS()

    var body: some View {
        Form {
            Section("Entity") {
                TextField("Name", text: $nameText)
                    .onSubmit {
                        Task { await model.updateEntityMeta(entityId: entity.id, name: nameText) }
                    }
                LabeledContent("Type", value: entity.kind.label)
                Picker("Layer", selection: Binding(
                    get: { entity.layer },
                    set: { newLayer in
                        Task { await model.updateEntityMeta(entityId: entity.id, layer: newLayer) }
                    }
                )) {
                    ForEach(EntityLayer.allCases) { layer in
                        Text(layer.title).tag(layer)
                    }
                }
                .pickerStyle(.segmented)

                Toggle("Visible", isOn: Binding(
                    get: { entity.visible },
                    set: { v in Task { await model.updateEntityMeta(entityId: entity.id, visible: v) } }
                ))
                Toggle("Frozen", isOn: Binding(
                    get: { entity.frozen },
                    set: { f in Task { await model.updateEntityMeta(entityId: entity.id, frozen: f) } }
                ))
            }

            Section("Transform (Affine Matrix)") {
                vectorRow("Position", x: $trs.posX, y: $trs.posY, z: $trs.posZ)
                vectorRow("Rotation°", x: $trs.rotX, y: $trs.rotY, z: $trs.rotZ)
                vectorRow("Scale", x: $trs.scaleX, y: $trs.scaleY, z: $trs.scaleZ)
                vectorRow("Skew", x: $trs.skewXY, y: $trs.skewXZ, z: $trs.skewYZ, labels: ("XY", "XZ", "YZ"))

                HStack {
                    Button("Apply Transform") {
                        Task { await model.applyTransform(entityId: entity.id, trs: trs) }
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                    .disabled(entity.frozen)

                    Spacer()

                    Button("Reset") {
                        trs = AffineTRS()
                        Task { await model.applyTransform(entityId: entity.id, trs: trs) }
                    }
                    .controlSize(.small)
                    .disabled(entity.frozen)
                }
            }

            if let key = entity.assetKey {
                Section("Retail Asset") {
                    Text(key)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
            }
        }
        .formStyle(.grouped)
        .onAppear { syncFromEntity() }
        .onChange(of: entity) { _, _ in syncFromEntity() }
    }

    private func syncFromEntity() {
        nameText = entity.name
        trs = AffineTRS.fromMat4(entity.transform)
    }

    private func vectorRow(
        _ title: String,
        x: Binding<Float>,
        y: Binding<Float>,
        z: Binding<Float>,
        labels: (String, String, String) = ("X", "Y", "Z")
    ) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(.caption.weight(.medium))
                .foregroundStyle(.secondary)
            HStack(spacing: 6) {
                axisField(labels.0, color: .red, value: x)
                axisField(labels.1, color: .green, value: y)
                axisField(labels.2, color: .blue, value: z)
            }
        }
        .disabled(entity.frozen)
    }

    private func axisField(_ axis: String, color: Color, value: Binding<Float>) -> some View {
        HStack(spacing: 4) {
            Text(axis)
                .font(.caption2.weight(.bold))
                .foregroundStyle(color)
            TextField("", value: value, format: .number.precision(.fractionLength(0...2)))
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .font(.caption.monospacedDigit())
                .accessibilityLabel(axis)
                .onSubmit {
                    Task { await model.applyTransform(entityId: entity.id, trs: trs) }
                }
        }
    }
}
