import SwiftUI

/// WF2-parity Terrain Paint, Sculpt & 1-Bit Tunnel Hole Inspector panel
/// matching `reference/wf2_modding/media/images/tutorial_blend_paint_panel.jpg`.
/// ledger: WF2-TERRAIN-01
struct TerrainPaintPanelView: View {
    @Bindable var model: StudioAppModel
    let terrain: TerrainSummary

    @State private var brushType: String = "circle"
    @State private var sculptTool: String = "raise"
    @State private var brushSize: Float = 14.0
    @State private var opacity: Float = 1.0
    @State private var falloff: Float = 0.5
    @State private var smoothSize: Int = 5
    @State private var selectedLayerIndex: Int = 1

    var body: some View {
        Form {
            Section("Terrain Paint Brush") {
                Picker("Brush Type", selection: $brushType) {
                    Text("Circle").tag("circle")
                    Text("Bitmap").tag("bitmap")
                    Text("Smooth").tag("smooth")
                }
                sliderRow("Size", value: $brushSize, range: 1...80, suffix: " m")
                sliderRow("Opacity", value: $opacity, range: 0.05...1.0, suffix: "")
                sliderRow("Falloff", value: $falloff, range: 0.0...1.0, suffix: "")

                if brushType == "smooth" {
                    Stepper("Smooth Size: \(smoothSize)", value: $smoothSize, in: 1...8)
                        .font(.caption.monospacedDigit())
                }

                Button("Apply Paint Stamp at Camera Target") {
                    Task { await applyPaintAtCamera() }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            }

            Section("Terrain Layers") {
                ForEach(Array(terrain.layers.enumerated()), id: \.offset) { idx, layer in
                    HStack(spacing: 8) {
                        Text("\(idx)")
                            .font(.caption2.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .frame(width: 14, alignment: .trailing)
                        Circle()
                            .fill(surfaceColor(layer.surface))
                            .frame(width: 12, height: 12)
                        Text(layer.name)
                            .font(.caption.weight(selectedLayerIndex == idx ? .semibold : .regular))
                        Spacer()
                        Text(layer.surface.capitalized)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 2)
                    .contentShape(Rectangle())
                    .onTapGesture { selectedLayerIndex = idx }
                    .contextMenu {
                        Button("Fill terrain with this layer") {
                            Task { await fillLayer(idx) }
                        }
                    }
                }
            }

            Section("Sculpt & 1-Bit Tunnel Holes") {
                Picker("Sculpt Tool", selection: $sculptTool) {
                    Text("Raise").tag("raise")
                    Text("Lower").tag("lower")
                    Text("Smooth").tag("smooth")
                    Text("Flatten").tag("flatten")
                    Text("Ramp").tag("ramp")
                }

                HStack(spacing: 8) {
                    Button("Sculpt Here") {
                        Task { await applySculptAtCamera() }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)

                    Button("Punch Tunnel Hole") {
                        Task { await applyHole(punch: true) }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
            }

            Section("Terrain Status (EODTDLT1)") {
                LabeledContent("Grid", value: "\(terrain.gridN)×\(terrain.gridN)")
                    .font(.caption.monospacedDigit())
                LabeledContent("Height Range", value: String(format: "%.1f m … %.1f m", terrain.minHeight, terrain.maxHeight))
                    .font(.caption.monospacedDigit())
                LabeledContent("Painted Cells", value: "\(terrain.paintedCells)")
                    .font(.caption.monospacedDigit())
                LabeledContent("Tunnel Holes", value: "\(terrain.holeCount)")
                    .font(.caption.monospacedDigit())
            }
        }
        .formStyle(.grouped)
    }

    private func sliderRow(_ title: String, value: Binding<Float>, range: ClosedRange<Float>, suffix: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(title).font(.caption)
                Spacer()
                Text(String(format: "%.2f%@", value.wrappedValue, suffix))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            Slider(value: value, in: range)
                .controlSize(.small)
        }
    }

    private func surfaceColor(_ surface: String) -> Color {
        switch surface {
        case "sand": Color.yellow.opacity(0.75)
        case "gravel": Color.gray
        case "asphalt": Color(white: 0.25)
        case "grass": Color.green.opacity(0.75)
        case "dirt", "mud": Color.brown
        default: Color.secondary
        }
    }

    private func cameraTargetXZ() -> (Float, Float) {
        let (_, _, f) = model.freecamPose.basis()
        return (
            model.freecamPose.pos[0] + f.0 * 15.0,
            model.freecamPose.pos[2] + f.2 * 15.0
        )
    }

    private func fillLayer(_ idx: Int) async {
        do {
            let out = try await model.client.fillTerrainLayer(layerIndex: idx)
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }

    private func applyPaintAtCamera() async {
        let (x, z) = cameraTargetXZ()
        do {
            let out = try await model.client.paintTerrainStroke(
                brush: brushType,
                layerIndex: selectedLayerIndex,
                x: x,
                z: z,
                radiusM: brushSize,
                opacity: opacity,
                falloff: falloff,
                smoothSize: smoothSize
            )
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }

    private func applySculptAtCamera() async {
        let (x, z) = cameraTargetXZ()
        do {
            let out = try await model.client.sculptTerrainStroke(
                tool: sculptTool,
                x: x,
                z: z,
                radiusM: brushSize,
                strength: 2.0,
                falloff: falloff
            )
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }

    private func applyHole(punch: Bool) async {
        let (x, z) = cameraTargetXZ()
        do {
            let out = try await model.client.setTerrainHole(
                x: x,
                z: z,
                radiusM: brushSize,
                punchHole: punch
            )
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }
}
