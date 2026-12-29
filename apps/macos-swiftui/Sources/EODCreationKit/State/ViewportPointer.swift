import Foundation

/// Runs Scene View mouse actions one at a time, in order. The mouse moves faster than the game
/// draws, so while one action waits only the newest cursor position is kept.
/// ledger: WF2-VIEW-01
@MainActor
final class ViewportPointer {
    enum Step {
        case hover(Float, Float)
        case leave
        case select(UInt64?)
        case press(Float, Float)
        case click(Float, Float)
        case drag(u: Float, v: Float, dx: Float, dy: Float, ground: Bool, align: Bool)
        case endDrag(cancel: Bool)
        case dropToGround(UInt64, align: Bool)
        case preview(String, Float, Float)
        case clearPreview
        case place(AssetSearchItem, Float, Float, align: Bool)
    }

    private enum Grip {
        case nothing
        case object(UInt64)
        case car(UInt32)
    }

    private unowned let model: StudioAppModel
    let link: CanvasLink
    private var waiting: [Step] = []
    private var running = false
    private var grip = Grip.nothing

    init(model: StudioAppModel) {
        self.model = model
        link = CanvasLink(client: model.client)
    }

    func send(_ step: Step) {
        guard model.liveStatus?.connected == true else {
            waiting.removeAll()
            return
        }
        if let last = waiting.last, let merged = Self.merge(last, step) {
            waiting[waiting.count - 1] = merged
        } else {
            waiting.append(step)
        }
        guard !running else { return }
        running = true
        Task {
            while !waiting.isEmpty {
                let next = waiting.removeFirst()
                do {
                    try await perform(next)
                } catch {
                    report(error, during: next)
                }
            }
            running = false
        }
    }

    /// A newer cursor position replaces one that has not been looked at yet.
    private static func merge(_ old: Step, _ new: Step) -> Step? {
        switch (old, new) {
        case (.hover, .hover), (.hover, .leave), (.leave, .leave), (.select, .select),
             (.preview, .preview), (.preview, .clearPreview), (.preview, .place):
            return new
        case let (.drag(_, _, dx0, dy0, _, _), .drag(u, v, dx, dy, ground, align)):
            return .drag(u: u, v: v, dx: dx0 + dx, dy: dy0 + dy, ground: ground, align: align)
        default:
            return nil
        }
    }

    private func perform(_ step: Step) async throws {
        switch step {
        case let .hover(u, v):
            let reply = try await link.run("hover", ["u": u, "v": v])
            model.hoveredName = reply.target?.name
        case .leave:
            model.hoveredName = nil
            _ = try await link.run("leave")
        case let .select(id):
            _ = try await link.run("select", id.map { ["entity_id": $0] } ?? [:])
        case let .press(u, v):
            grip = .nothing
            let reply = try await link.run("press", ["u": u, "v": v])
            if let id = reply.grabId {
                grip = .object(id)
            } else if let slot = reply.carSlot {
                grip = .car(slot)
            }
        case let .click(u, v):
            let reply = try await link.run("click", ["u": u, "v": v])
            if model.activeScene?.viewport.tool == .ruler {
                await model.refreshActiveScene()
            } else {
                model.selectedEntityId = reply.target?.entityId
                if reply.target?.entityId != nil { model.inspectorPresented = true }
            }
        case let .drag(u, v, dx, dy, ground, align):
            try await drag(u, v, dx, dy, ground, align)
        case let .endDrag(cancel):
            defer { grip = .nothing }
            switch grip {
            case .object:
                let reply = try await link.run("end_drag", ["cancel": cancel])
                model.note(reply.sync)
                await model.refreshActiveScene()
            case .car:
                model.dragGrabbedCar(dx: 0, dy: 0, commit: true)
            case .nothing:
                break
            }
        case let .dropToGround(id, align):
            let reply = try await link.run("drop_to_ground", ["entity_id": id, "align": align])
            model.note(reply.sync)
            await model.refreshActiveScene()
        case let .preview(key, u, v):
            _ = try await link.run("preview", ["asset_key": key, "u": u, "v": v])
        case .clearPreview:
            _ = try await link.run("clear_preview")
        case let .place(item, u, v, align):
            let reply = try await link.run("place_at", ["u": u, "v": v])
            await model.spawnRetailAsset(item, at: reply.pos)
            if align, let id = model.selectedEntityId {
                send(.dropToGround(id, align: true))
            }
        }
    }

    private func drag(_ u: Float, _ v: Float, _ dx: Float, _ dy: Float, _ ground: Bool, _ align: Bool) async throws {
        switch grip {
        case .nothing:
            break
        case let .object(id):
            let reply = try await link.run(
                "drag",
                ["entity_id": id, "u": u, "v": v, "on_ground": ground, "align": align]
            )
            model.note(reply.sync)
            model.dragTick &+= 1
        case let .car(slot):
            if model.grabbedCarSlot == nil { await model.grabCar(slot) }
            model.dragGrabbedCar(dx: dx, dy: dy, commit: false)
        }
    }

    /// A missed hover is not worth a message; anything the user asked for is.
    private func report(_ error: any Error, during step: Step) {
        switch step {
        case .hover, .leave, .select, .preview, .clearPreview:
            break
        case .drag:
            grip = .nothing
            model.errorBanner = error.localizedDescription
        default:
            model.errorBanner = error.localizedDescription
        }
    }
}
