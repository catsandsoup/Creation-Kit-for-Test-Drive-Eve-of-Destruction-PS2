import SwiftUI

/// Settings for painting and shaping the ground, as in Wreckfest's Terrain Paint panel
/// (`tutorial_blend_paint_panel.jpg`). The work itself happens on the picture.
/// ledger: WF2-TERRAIN-01
struct TerrainPaintPanelView: View {
    @Bindable var model: StudioAppModel
    @Bindable var tools: EditTools
    let terrain: TerrainSummary

    var body: some View {
        Form {
            Section("Tool") {
                Picker("Tool", selection: $tools.ground) {
                    ForEach(EditTools.Ground.allCases) { Label($0.title, systemImage: $0.image).tag($0) }
                }
            }
            if tools.ground == .paint { paintBrush } else { shapeBrush }
            Section("Layers") {
                ForEach(Array(terrain.layers.enumerated()), id: \.offset) { index, layer in layerRow(index, layer) }
            }
            Section("Ground") {
                LabeledContent("Lowest and Highest Change", value: String(format: "%.1f m, %.1f m", terrain.minHeight, terrain.maxHeight))
                LabeledContent("Painted Spots", value: terrain.paintedCells.formatted())
                LabeledContent("Hole Spots", value: terrain.holeCount.formatted())
            }
            .font(.caption.monospacedDigit())
        }
        .formStyle(.grouped)
    }

    private var paintBrush: some View {
        Section("Brush Settings") {
            Picker("Brush Type", selection: $tools.paintBrush) {
                Text("Circle").tag("circle")
                Text("Bitmap").tag("bitmap")
                Text("Smooth").tag("smooth")
            }
            ValueSlider("Size", $tools.paintSize, 0.5...80)
            ValueSlider("Opacity", $tools.paintOpacity, 0.05...1, format: "%.2f")
            ValueSlider("Falloff", $tools.paintFalloff, 0...1, format: "%.2f")
            if tools.paintBrush == "smooth" {
                Stepper("Smooth Size: \(tools.smoothSize)", value: $tools.smoothSize, in: 1...8)
                    .font(.caption.monospacedDigit())
            }
        }
    }

    private var shapeBrush: some View {
        Section("Brush Settings") {
            ValueSlider(tools.ground == .ramp ? "Half Width" : "Size", $tools.sculptSize, 0.5...80)
            switch tools.ground {
            case .raise, .lower: ValueSlider("Speed", $tools.sculptSpeed, 0.2...30, format: "%.1f m/s")
            case .smooth, .flatten: ValueSlider("Strength", $tools.sculptStrength, 0.05...1, format: "%.2f")
            default: EmptyView()
            }
            if tools.ground != .hole, tools.ground != .fill { ValueSlider("Falloff", $tools.sculptFalloff, 0...1, format: "%.2f") }
        }
    }

    private func layerRow(_ index: Int, _ layer: TerrainLayerDef) -> some View {
        let chosen = tools.layer == index
        return Button {
            tools.layer = index
            tools.ground = .paint
        } label: {
            HStack(spacing: 8) {
                Text("\(index)")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .frame(width: 14, alignment: .trailing)
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .fill(Self.color(layer.surface))
                    .frame(width: 18, height: 18)
                Text(layer.name).font(.caption.weight(chosen ? .semibold : .regular))
                Spacer()
                if chosen { Image(systemName: "checkmark").font(.caption).foregroundStyle(.orange) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .contextMenu {
            Button("Fill Terrain with This Layer") {
                Task { await model.edit(["cmd": "fill_terrain_layer", "layer_index": index]) }
            }
        }
    }

    private static func color(_ surface: String) -> Color {
        switch surface {
        case "sand": .yellow.opacity(0.75)
        case "gravel": .gray
        case "asphalt": Color(white: 0.25)
        case "grass": .green.opacity(0.75)
        case "dirt", "mud": .brown
        default: .secondary
        }
    }
}
