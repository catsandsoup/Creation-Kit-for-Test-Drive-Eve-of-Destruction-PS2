import SwiftUI

/// A slider with its value beside it. With `done` it reports only when the mouse lets go, so that one
/// pull is one Undo step.
/// ledger: WF2-EDIT-01
struct ValueSlider: View {
    let title: String
    let value: Float
    let range: ClosedRange<Float>
    var format = "%.1f m"
    var live: (Float) -> Void = { _ in }
    var done: (Float) -> Void = { _ in }
    @State private var pulled: Float?

    init(
        _ title: String, _ value: Float, _ range: ClosedRange<Float>, format: String = "%.1f m",
        live: @escaping (Float) -> Void = { _ in }, done: @escaping (Float) -> Void = { _ in }
    ) {
        (self.title, self.value, self.range, self.format, self.live, self.done) = (title, value, range, format, live, done)
    }

    init(_ title: String, _ value: Binding<Float>, _ range: ClosedRange<Float>, format: String = "%.1f m") {
        self.init(title, value.wrappedValue, range, format: format, live: { value.wrappedValue = $0 })
    }

    var body: some View {
        LabeledContent {
            HStack(spacing: 8) {
                Slider(
                    value: Binding(get: { min(range.upperBound, max(range.lowerBound, pulled ?? value)) }, set: { pulled = $0; live($0) }),
                    in: range
                ) { pulling in
                    guard !pulling, let to = pulled else { return }
                    pulled = nil
                    done(to)
                }
                .labelsHidden()
                .controlSize(.small)
                Text(String(format: format, pulled ?? value))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .frame(width: 58, alignment: .trailing)
            }
        } label: {
            Text(title).font(.caption)
        }
        .accessibilityLabel(title)
    }
}

/// The picture a line is made of, and how to change it.
struct MaterialRow: View {
    @Bindable var model: StudioAppModel
    let key: String?

    var body: some View {
        LabeledContent("Material") {
            Text(key.map { ($0 as NSString).lastPathComponent } ?? "Plain")
                .lineLimit(1)
                .foregroundStyle(.secondary)
        }
        .font(.caption)
        if let asset = model.selectedAsset, asset.key.hasPrefix("tex/"), asset.key != key {
            Button("Use \(asset.name)") { Task { await model.setMaterial(asset) } }
                .controlSize(.small)
        } else {
            Text("Choose a picture under Textures or Decals in the Asset Library, or drag one onto the track.")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
    }
}

/// A line in one of the lists. Click it to edit it on the picture.
struct PathRow: View {
    @Bindable var model: StudioAppModel
    let info: PathInfo
    let image: String

    var body: some View {
        let chosen = model.tools.path == info.path
        Button {
            model.choosePath(chosen ? nil : info.path)
        } label: {
            HStack(spacing: 6) {
                Image(systemName: image)
                    .font(.caption)
                    .foregroundStyle(chosen ? .orange : .secondary)
                Text(info.name)
                    .font(.caption.weight(chosen ? .semibold : .regular))
                    .lineLimit(1)
                Spacer(minLength: 4)
                Text(String(format: "%d pts · %.0f m", info.points, info.lengthM))
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
        .contextMenu {
            Button("Delete", role: .destructive) { Task { await model.deletePath(info.path) } }
        }
    }
}

/// The tools of a painting mode, on the picture.
/// ledger: WF2-EDIT-01
struct ModeToolsPill: View {
    @Bindable var model: StudioAppModel
    @Bindable var tools: EditTools
    let mode: TrackEditMode

    var body: some View {
        HStack(spacing: 4) {
            switch mode {
            case .terrainPaint:
                ForEach(EditTools.Ground.allCases) { t in
                    tool(t.title, t.image, active: tools.ground == t) { tools.ground = t }
                }
            case .foliagePaint:
                ForEach(EditTools.Plants.allCases) { t in
                    tool(t.title, t.image, active: tools.plants == t) { tools.plants = t }
                }
            case .terrainDecals:
                tool("Edit Points", "cursorarrow", active: !tools.isDrawing) { model.finishDrawing() }
                tool("New Decal", "plus", active: tools.isDrawing) { model.startLine(.decal) }
            case .navigation:
                navigation
            case .sceneEdit:
                EmptyView()
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(.ultraThinMaterial, in: Capsule())
        .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
        .shadow(color: .black.opacity(0.28), radius: 8, y: 3)
    }

    @ViewBuilder
    private var navigation: some View {
        let hasRoad = !model.paths(.mainRoute).isEmpty
        tool("Edit Points", "cursorarrow", active: !tools.isDrawing && tools.racePart == nil) { model.finishDrawing() }
        if !hasRoad {
            tool("Draw Road", "point.topleft.down.to.point.bottomright.curvepath", active: tools.isDrawing) { model.startLine(.mainRoute) }
        } else {
            tool("Alternative Route", "arrow.triangle.branch", active: tools.isDrawing) { model.startLine(.altRoute) }
        }
        Divider().frame(height: 18)
        ForEach(EditTools.RacePart.allCases) { part in
            tool(part.title, part.image, active: tools.racePart == part) {
                tools.forgetLine()
                tools.racePart = part
                InteractiveMetalView.takeKeys()
            }
            .disabled(!hasRoad && (part == .startLine || part == .checkpoint))
        }
    }

    private func tool(_ title: String, _ image: String, active: Bool, _ action: @escaping () -> Void) -> some View {
        Button {
            action()
            InteractiveMetalView.takeKeys()
        } label: {
            Image(systemName: image)
                .font(.system(size: 12, weight: active ? .semibold : .regular))
                .foregroundStyle(active ? Color.white : Color.primary)
                .frame(width: 28, height: 24)
                .background(active ? AnyShapeStyle(.orange) : AnyShapeStyle(.clear), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
        }
        .buttonStyle(.plain)
        .help(title)
        .accessibilityLabel(title)
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}

extension EditTools {
    /// One line about what the mouse does now.
    func hint(for mode: TrackEditMode) -> String {
        if mode == .sceneEdit || mode == .terrainDecals || mode == .navigation {
            if isDrawing { return "Click adds points · Click the first point closes a loop · Return or right click ends" }
            if let racePart {
                switch racePart {
                case .startLine: return "Click a road point to start and finish there · Esc ends"
                case .checkpoint: return "Click a road point to add or remove a checkpoint · Esc ends"
                case .pitPoint: return "Click the ground to place the pit point · Esc ends"
                case .obstacle: return "Click the ground to mark an obstacle, click it again to remove it · Esc ends"
                }
            }
            if path != nil { return "Drag points to bend the line · ⌥ click on the line adds a point · Delete removes the chosen point · Esc ends" }
        }
        switch mode {
        case .sceneEdit:
            return "Click selects · Drag moves · Pull a coloured handle for one direction · ⌃ drag follows the ground · Right mouse + WASD flies · F frames · F4 drives"
        case .terrainPaint where ground == .ramp: return "Drag from the bottom of the ramp to its top · ⇧ wheel sets the width"
        case .terrainPaint: return "Hold the mouse button to work on the ground · ⇧ wheel sets the size · One stroke is one Undo step"
        case .foliagePaint: return "Hold the mouse button on the ground · ⇧ wheel sets the size · ⌃ wheel sets the density"
        case .terrainDecals: return "Click a decal to edit it, or press + to draw a new one"
        case .navigation: return "Click a route to edit it, or draw a new one with the tools above"
        }
    }
}
