import SwiftUI

/// WF2-parity Terrain Decals panel (`WF2-DECALS-01`).
/// ledger: WF2-DECALS-01
struct TerrainDecalsPanelView: View {
    @Bindable var model: StudioAppModel
    let decalCount: Int
    @State private var decalName: String = "Road Line"
    @State private var widthM: Float = 3.0

    var body: some View {
        Form {
            Section("Terrain Decals") {
                TextField("Decal Name", text: $decalName)
                HStack {
                    Text("Width").font(.caption)
                    Spacer()
                    Text(String(format: "%.1f m", widthM)).font(.caption.monospacedDigit())
                }
                Slider(value: $widthM, in: 0.5...20.0).controlSize(.small)

                Button("New Decal at Camera Target") {
                    Task { await addDecalAtCamera() }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            }

            Section("Container Status") {
                LabeledContent("Active Decals", value: "\(decalCount)")
                    .font(.caption.monospacedDigit())
            }
        }
        .formStyle(.grouped)
    }

    private func addDecalAtCamera() async {
        let (_, _, f) = model.freecamPose.basis()
        let x = model.freecamPose.pos[0] + f.0 * 12.0
        let z = model.freecamPose.pos[2] + f.2 * 12.0
        do {
            let out = try await model.client.callDispatch([
                "cmd": "add_terrain_decal",
                "name": decalName.isEmpty ? "Decal" : decalName,
                "position": [x, 0.0, z],
                "width_m": widthM
            ])
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }
}

/// WF2-parity Foliage Paint panel (`WF2-FOLIAGE-01`).
/// ledger: WF2-FOLIAGE-01
struct FoliagePaintPanelView: View {
    @Bindable var model: StudioAppModel
    let foliageCount: Int
    @State private var radiusM: Float = 18.0
    @State private var density: Float = 1.5
    @State private var maxSlopeDeg: Float = 35.0
    @State private var strokeSeed: Int = 1

    var body: some View {
        Form {
            Section("Foliage Brush") {
                HStack {
                    Text("Radius").font(.caption)
                    Spacer()
                    Text(String(format: "%.1f m", radiusM)).font(.caption.monospacedDigit())
                }
                Slider(value: $radiusM, in: 2...80).controlSize(.small)

                HStack {
                    Text("Density").font(.caption)
                    Spacer()
                    Text(String(format: "%.1f", density)).font(.caption.monospacedDigit())
                }
                Slider(value: $density, in: 0.2...10.0).controlSize(.small)

                HStack {
                    Text("Max Slope").font(.caption)
                    Spacer()
                    Text(String(format: "%.0f°", maxSlopeDeg)).font(.caption.monospacedDigit())
                }
                Slider(value: $maxSlopeDeg, in: 5...80).controlSize(.small)

                HStack(spacing: 8) {
                    Button("Paint Here") {
                        Task { await paintFoliageAtCamera() }
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)

                    Button("Clear All", role: .destructive) {
                        Task { await clearAllFoliage() }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(foliageCount == 0)
                }
            }

            Section("Instanced Foliage") {
                LabeledContent("Instances (Outside Hierarchy)", value: "\(foliageCount)")
                    .font(.caption.monospacedDigit())
            }
        }
        .formStyle(.grouped)
    }

    private func paintFoliageAtCamera() async {
        let (_, _, f) = model.freecamPose.basis()
        let x = model.freecamPose.pos[0] + f.0 * 15.0
        let z = model.freecamPose.pos[2] + f.2 * 15.0
        strokeSeed += 1
        do {
            let out = try await model.client.callDispatch([
                "cmd": "paint_foliage_stroke",
                "asset_key": model.selectedAsset?.key ?? "obj::foliage_tree",
                "x": x,
                "z": z,
                "radius_m": radiusM,
                "density": density,
                "seed": strokeSeed,
                "max_slope_deg": maxSlopeDeg
            ])
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }

    private func clearAllFoliage() async {
        do {
            let out = try await model.client.callDispatch(["cmd": "clear_foliage"])
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }
}
