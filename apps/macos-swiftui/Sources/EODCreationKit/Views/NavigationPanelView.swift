import SwiftUI

/// WF2-parity Navigation & Track Check panel matching `ai_navigation_panel.jpg`.
/// ledger: WF2-NAV-01
struct NavigationPanelView: View {
    @Bindable var model: StudioAppModel
    let scene: ActiveSceneSnapshot
    @State private var checkpointCount: Int = 4

    var body: some View {
        let pts = scene.navPointCount ?? 0
        let cps = scene.navCheckpointCount ?? 0
        let hasPit = scene.navHasPit ?? false

        Form {
            Section("Track Checklist") {
                checklistRow("Road", ok: pts >= 3, detail: "\(pts) spline points")
                checklistRow("Checkpoints", ok: cps > 0, detail: "\(cps) checkpoints")
                checklistRow("Pit Point", ok: hasPit, detail: hasPit ? "Placed" : "Missing")
                checklistRow("Splines", ok: (scene.splineCount ?? 0) > 0, detail: "\(scene.splineCount ?? 0) splines")
            }

            Section("Quick Authoring") {
                Button("Generate Oval Main Road (4 pts)") {
                    Task { await generateDefaultOval() }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)

                HStack {
                    Stepper("Checkpoints: \(checkpointCount)", value: $checkpointCount, in: 1...32)
                        .font(.caption.monospacedDigit())
                    Button("Add Evenly") {
                        Task { await addCheckpointsEvenly() }
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(pts < 2)
                }

                Button("Place Pit Point at Camera") {
                    Task { await placePitAtCamera() }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .formStyle(.grouped)
    }

    private func checklistRow(_ title: String, ok: Bool, detail: String) -> some View {
        HStack(spacing: 8) {
            Image(systemName: ok ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                .foregroundStyle(ok ? Color.green : Color.orange)
            Text(title).font(.caption.weight(.medium))
            Spacer()
            Text(detail)
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
        }
    }

    private func generateDefaultOval() async {
        let cx = model.freecamPose.pos[0]
        let cz = model.freecamPose.pos[2]
        let pts: [[String: Any]] = [
            ["pos": [cx - 40, 0, cz - 40], "race_half_width_m": 8.0, "outer_half_width_m": 12.0],
            ["pos": [cx + 40, 0, cz - 40], "race_half_width_m": 8.0, "outer_half_width_m": 12.0],
            ["pos": [cx + 40, 0, cz + 40], "race_half_width_m": 8.0, "outer_half_width_m": 12.0],
            ["pos": [cx - 40, 0, cz + 40], "race_half_width_m": 8.0, "outer_half_width_m": 12.0],
        ]
        do {
            let out = try await model.client.callDispatch([
                "cmd": "set_nav_main_route",
                "closed": true,
                "points": pts
            ])
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }

    private func addCheckpointsEvenly() async {
        do {
            let out = try await model.client.callDispatch([
                "cmd": "add_nav_checkpoints_evenly",
                "count": checkpointCount
            ])
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }

    private func placePitAtCamera() async {
        do {
            let out = try await model.client.callDispatch([
                "cmd": "set_nav_start_and_pit",
                "pit_point": [model.freecamPose.pos[0], 0.0, model.freecamPose.pos[2]]
            ])
            await model.refreshActiveScene()
            model.showStatusToast(out.message)
        } catch {
            model.errorBanner = error.localizedDescription
        }
    }
}
