import SwiftUI

/// The race on this track, as in Wreckfest's Navigation panel (`ai_navigation_panel.jpg`): a
/// checklist, the routes, and the width of the road.
/// ledger: WF2-NAV-01
struct NavigationPanelView: View {
    @Bindable var model: StudioAppModel
    @Bindable var tools: EditTools
    let scene: ActiveSceneSnapshot
    @State private var checkpointCount = 4
    @State private var wholeRoute = true

    var body: some View {
        let road = scene.paths.first { $0.path.kind == .mainRoute }
        Form {
            Section("Checklist") {
                checklist(road)
            }
            if let issues = tools.issues { found(issues) }
            Section("Routes") {
                ForEach(model.paths(.mainRoute, .altRoute)) { PathRow(model: model, info: $0, image: "road.lanes") }
                Button(road == nil ? "Draw Road" : "New Alternative Route", systemImage: "plus") {
                    model.startLine(road == nil ? .mainRoute : .altRoute)
                }
                .controlSize(.small)
            }
            if let route = model.chosenPath, route.path.isRoute { widths(route) }
        }
        .formStyle(.grouped)
    }

    @ViewBuilder
    private func checklist(_ road: PathInfo?) -> some View {
        row("Road", ok: (road?.points ?? 0) >= 3, road.map { String(format: "%.2f km, %d points", $0.lengthM / 1000, $0.points) } ?? "Not drawn yet")
        row("Start Line", ok: road != nil, road == nil ? "Needs a road" : "At point \(scene.nav.startIndex + 1)")
        row("Checkpoints", ok: !scene.nav.checkpoints.isEmpty, "\(scene.nav.checkpoints.count)")
        HStack {
            Stepper("Checkpoints: \(checkpointCount)", value: $checkpointCount, in: 1...32)
                .font(.caption.monospacedDigit())
            Button("Add Evenly") {
                Task { await model.edit(["cmd": "add_nav_checkpoints_evenly", "count": checkpointCount]) }
            }
            .controlSize(.small)
            .disabled((road?.points ?? 0) < 2)
        }
        row("Pit Point", ok: scene.nav.pitPoint != nil, scene.nav.pitPoint == nil ? "Missing" : "Placed") {
            if let spot = scene.nav.pitPoint {
                Button("Show") { model.jump(to: spot) }.controlSize(.mini)
            }
        }
        row("Check", ok: tools.issues?.isEmpty, tools.issues.map { $0.isEmpty ? "No problems" : "\($0.count) to look at" } ?? "Not checked") {
            Button("Check") { Task { await model.checkTrack() } }.controlSize(.mini)
        }
    }

    private func row(_ title: String, ok: Bool?, _ detail: String, @ViewBuilder button: () -> some View = { EmptyView() }) -> some View {
        HStack(spacing: 8) {
            Image(systemName: ok == true ? "checkmark.circle.fill" : ok == false ? "exclamationmark.triangle.fill" : "circle.dashed")
                .foregroundStyle(ok == true ? Color.green : ok == false ? Color.orange : Color.secondary)
            Text(title).font(.caption.weight(.medium))
            Spacer()
            Text(detail)
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
            button()
        }
    }

    private func found(_ issues: [TrackIssue]) -> some View {
        Section("Found by Check") {
            if issues.isEmpty { Text("No problems").font(.caption).foregroundStyle(.secondary) }
            ForEach(Array(issues.enumerated()), id: \.offset) { _, issue in
                Button {
                    model.jump(to: issue.location)
                } label: {
                    Label(issue.message, systemImage: issue.severity == "error" ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                        .font(.caption)
                        .foregroundStyle(issue.severity == "error" ? .red : .orange)
                }
                .buttonStyle(.plain)
                .help("Show this place")
            }
        }
    }

    private func widths(_ route: PathInfo) -> some View {
        Section(route.name) {
            Toggle("Loop", isOn: Binding(get: { route.closed }, set: { closed in
                Task { await model.editPath(route.path, ["edit": "set_closed", "closed": closed]) }
            }))
            Picker("Width of", selection: $wholeRoute) {
                Text("Whole Route").tag(true)
                Text("Chosen Point").tag(false)
            }
            .pickerStyle(.segmented)
            ValueSlider("Race Area", route.widthM, 3...60, done: { setWidth(route, $0, route.outerM ?? $0) })
            ValueSlider("Outer Area", route.outerM ?? route.widthM, 3...90, done: { setWidth(route, min(route.widthM, $0), $0) })
            HStack {
                Button("Turn Around") { Task { await model.editPath(route.path, ["edit": "reverse"]) } }
                Spacer()
                Button("Delete Route", role: .destructive) { Task { await model.deletePath(route.path) } }
            }
            .controlSize(.small)
        }
        .font(.caption)
    }

    private func setWidth(_ route: PathInfo, _ race: Float, _ outer: Float) {
        var change: [String: any Sendable] = ["edit": "set_width", "width_m": race, "outer_m": max(race, outer)]
        if !wholeRoute {
            guard let point = tools.point else {
                model.errorBanner = "Click a point of the route first"
                return
            }
            change["index"] = point
        }
        Task { await model.editPath(route.path, change) }
    }
}
