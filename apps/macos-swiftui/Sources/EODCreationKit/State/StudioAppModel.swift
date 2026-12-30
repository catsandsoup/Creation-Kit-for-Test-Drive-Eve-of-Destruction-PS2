import AppKit
import Foundation
import Observation

enum SidebarSection: String, CaseIterable, Identifiable, Sendable {
    case home
    case myProjects
    case assetLibrary

    var id: String { rawValue }

    var title: String {
        switch self {
        case .home: "Home"
        case .myProjects: "My Projects"
        case .assetLibrary: "Asset Library"
        }
    }

    var systemImage: String {
        switch self {
        case .home: "house"
        case .myProjects: "folder"
        case .assetLibrary: "square.grid.2x2"
        }
    }
}

enum NewProjectInitialMode: Sendable {
    case blank
    case template(RetailTrackTemplate?)
}

@MainActor
@Observable
final class StudioAppModel {
    let client = StudioClient()

    var selectedSection: SidebarSection = .home
    var inspectorPresented: Bool = false

    var retailStatus: RetailInstallStatus?
    var catalogSummary: CatalogSummary?
    var templates: [RetailTrackTemplate] = []
    var projectsDir: String = ""
    var projects: [ProjectCardSummary] = []

    var activeTab: AssetTab = .objects
    var assetSearchText: String = ""
    var selectedCategory: String?
    var assetResult: AssetSearchResult?
    var selectedAsset: AssetSearchItem?
    var selectedProject: ProjectCardSummary?

    var activeScene: ActiveSceneSnapshot?
    var selectedEntityId: UInt64?
    var placementLayer: EntityLayer = .permanent
    var lobbyBusy = false
    var showAssetDrawer: Bool = true
    var liveStatus: LiveSessionStatus?
    var lastDeltaSync: DeltaSyncReport?
    /// What the middle of the picture shows, measured whenever the camera comes to rest.
    @ObservationIgnored var lookedAt: [Float]?
    @ObservationIgnored var editorKeyMonitor: Any?
    /// Counts drag steps, so what is drawn over the picture follows the object.
    var dragTick: Int = 0
    var hoveredName: String?
    var hotHandle: Int?
    let tools = EditTools()
    @ObservationIgnored private(set) lazy var assistant = AssistantModel(client: client)
    /// The asset being dragged over the viewport.
    var draggedAsset: AssetSearchItem?
    @ObservationIgnored var libraryDragCancelled = false
    /// Whether the race keeps going behind the editor. The Scene View pauses it otherwise.
    var sceneViewRuns: Bool = false
    /// The running game has this track's edits.
    var gameHasScene: Bool = false
    @ObservationIgnored var resyncFailures = 0
    @ObservationIgnored private(set) lazy var pointer = ViewportPointer(model: self)
    var isLaunchingLive: Bool = false
    var freecamPose: FreecamPose = FreecamPose()
    var cameraSyncToken: Int = 0
    var overlayFrame: OverlayFrame = .empty
    /// Width to height of the game camera, which is not the shape of the window.
    var viewportAspect: Float = 16.0 / 9.0
    /// How much of the window the picture fills, across and down.
    var pictureScale: SIMD2<Float> = [1, 1]
    var viewportFocused: Bool = false
    var isEditingTrack: Bool { activeScene != nil }

    var selectedEntity: SceneEntity? {
        guard let id = selectedEntityId else { return nil }
        return activeScene?.entities.first { $0.id == id }
    }

    var showNewProjectSheet: Bool = false
    var newProjectMode: NewProjectInitialMode = .blank
    var projectPendingTrash: ProjectCardSummary?

    var isIndexing: Bool = false
    var statusBanner: String?
    var errorBanner: String?

    private var searchTask: Task<Void, Never>?
    private var bannerDismissTask: Task<Void, Never>?
    var livePollTask: Task<Void, Never>?
    private var thumbCache: [String: NSImage] = [:]

    func showStatusToast(_ message: String, autoDismiss: Bool = true) {
        bannerDismissTask?.cancel()
        statusBanner = message
        if autoDismiss {
            bannerDismissTask = Task { [weak self] in
                try? await Task.sleep(for: .seconds(3))
                guard !Task.isCancelled else { return }
                self?.statusBanner = nil
            }
        }
    }

    func bootstrap() async {
        do {
            async let statusTask = client.detectRetail()
            async let summaryTask = client.catalogSummary()
            async let projectsTask = client.listProjects()

            let (status, summary, projData) = try await (statusTask, summaryTask, projectsTask)
            self.retailStatus = status
            self.catalogSummary = summary
            self.projectsDir = projData.projectsDir
            self.projects = projData.projects

            if summary.indexed {
                await loadIndexedData()
            } else if status.discValid {
                await reindexRetailAssets()
            }
        } catch {
            self.errorBanner = error.localizedDescription
        }
    }

    func reindexRetailAssets() async {
        guard !isIndexing else { return }
        isIndexing = true
        errorBanner = nil
        showStatusToast("Indexing retail archives in Rust...", autoDismiss: false)
        defer { isIndexing = false }
        do {
            let outcome = try await client.indexRetailAssets()
            showStatusToast(outcome.message)
            catalogSummary = try await client.catalogSummary()
            await loadIndexedData()
        } catch {
            errorBanner = error.localizedDescription
            statusBanner = nil
        }
    }

    func loadIndexedData() async {
        do {
            templates = try await client.listTemplates()
            await refreshAssetsNow()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func scheduleAssetSearch() {
        searchTask?.cancel()
        searchTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(90))
            guard !Task.isCancelled else { return }
            await self?.refreshAssetsNow()
        }
    }

    func refreshAssetsNow() async {
        let tab = activeTab
        let query = assetSearchText
        let cat = tab == .objects ? selectedCategory : nil
        do {
            let res = try await client.queryAssets(tab: tab, search: query, category: cat, limit: 240)
            self.assetResult = res
            if let current = selectedAsset, !res.items.contains(current) {
                selectedAsset = res.items.first
            }
        } catch {
            self.errorBanner = error.localizedDescription
        }
    }

    func openNewProject(mode: NewProjectInitialMode) {
        newProjectMode = mode
        showNewProjectSheet = true
    }

    func createProject(
        name: String,
        description: String,
        author: String,
        version: String,
        trackName: String,
        gameMode: String,
        weather: String,
        origin: TrackOriginSpec
    ) async -> Bool {
        do {
            let dir = projectsDir.isEmpty
                ? (NSHomeDirectory() + "/Library/Application Support/EODCreationKit/Projects")
                : projectsDir
            let outcome = try await client.createProject(
                parentDir: dir,
                projectName: name,
                description: description,
                author: author,
                version: version,
                firstTrackName: trackName,
                gameMode: gameMode,
                weather: weather,
                origin: origin
            )
            showStatusToast("Created \(name)")
            errorBanner = nil
            let projData = try await client.listProjects()
            projectsDir = projData.projectsDir
            projects = projData.projects
            selectedProject = projects.first { $0.bundleDir == outcome.bundleDir }
            activeScene = try await client.activeSceneSnapshot()
            selectedEntityId = nil
            inspectorPresented = true   // opening it later would shift the picture under the cursor
            return true
        } catch {
            errorBanner = error.localizedDescription
            return false
        }
    }

    func openProject(_ project: ProjectCardSummary) async {
        do {
            _ = try await client.openProject(bundleDir: project.bundleDir)
            selectedProject = project
            activeScene = try await client.activeSceneSnapshot()
            selectedEntityId = nil
            inspectorPresented = true   // opening it later would shift the picture under the cursor
            showStatusToast("Opened \(project.name)")
            errorBanner = nil
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func returnToStartScreen() {
        livePollTask?.cancel()
        assistant.leave()
        activeScene = nil
        tools.forgetLine()
        selectedEntityId = nil
        inspectorPresented = false
    }

    func refreshActiveScene() async {
        do {
            let snap = try await client.activeSceneSnapshot()
            activeScene = snap
            if let sel = selectedEntityId, !snap.entities.contains(where: { $0.id == sel }) {
                selectedEntityId = nil
            }
            if let path = tools.path, !snap.paths.contains(where: { $0.path == path }) { tools.forgetLine() }
            await flushPendingDeltasIfLive()
            pointer.send(.select(selectedEntityId))
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func setTrackEditMode(_ mode: TrackEditMode) async {
        do {
            _ = try await client.setTrackEditMode(mode)
            tools.forgetLine()
            inspectorPresented = true
            await refreshActiveScene()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func spawnRetailAsset(_ item: AssetSearchItem, at worldPos: [Float]? = nil) async {
        do {
            let pos = worldPos ?? freecamPose.raycastCursorPlacement(u: 0.5, v: 0.5, aspect: max(0.2, viewportAspect))
            let trs = AffineTRS(posX: pos[0], posY: pos[1], posZ: pos[2])
            let outcome = try await client.spawnEntity(
                name: item.name,
                kind: .assetProp,
                layer: placementLayer,
                assetKey: item.key,
                transform: trs.toMat4()
            )
            await refreshActiveScene()
            selectedEntityId = activeScene?.entities.last?.id
            inspectorPresented = true
            InteractiveMetalView.takeKeys()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func spawnBarrier(kind: EntityKind) async {
        do {
            let isHeight = kind == .invisibleHeightBarrier
            // Where the view is looking, like any other new object.
            let live = liveStatus?.connected == true
            let spot = live ? try await pointer.link.run("place_at", ["u": 0.5, "v": 0.5]).pos : nil
            let ground = spot
                ?? freecamPose.raycastCursorPlacement(u: 0.5, v: 0.5, aspect: max(0.2, viewportAspect))
            let trs = AffineTRS(
                posX: ground[0],
                posY: ground[1] + (isHeight ? 18 : 0),
                posZ: ground[2],
                scaleX: isHeight ? 40 : 12,
                scaleY: isHeight ? 1 : 4,
                scaleZ: isHeight ? 40 : 1
            )
            let outcome = try await client.spawnEntity(
                name: isHeight ? "Height Barrier" : "Track Barrier",
                kind: kind,
                layer: .permanent,
                assetKey: nil,
                transform: trs.toMat4()
            )
            await refreshActiveScene()
            selectedEntityId = activeScene?.entities.last?.id
            inspectorPresented = true
            InteractiveMetalView.takeKeys()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func applyTransform(entityId: UInt64, trs: AffineTRS) async {
        do {
            _ = try await client.setEntityTransform(entityId: entityId, transform: trs.toMat4())
            await refreshActiveScene()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func updateEntityMeta(
        entityId: UInt64,
        name: String? = nil,
        visible: Bool? = nil,
        frozen: Bool? = nil,
        layer: EntityLayer? = nil
    ) async {
        do {
            _ = try await client.updateEntityMeta(
                entityId: entityId,
                name: name,
                visible: visible,
                frozen: frozen,
                layer: layer
            )
            await refreshActiveScene()
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func duplicateEntity(_ entityId: UInt64) async {
        do {
            let outcome = try await client.duplicateEntity(entityId: entityId)
            await refreshActiveScene()
            selectedEntityId = activeScene?.entities.last?.id
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func deleteEntity(_ entityId: UInt64) async {
        do {
            let outcome = try await client.deleteEntity(entityId: entityId)
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func cleanChaos() async {
        do {
            let outcome = try await client.cleanChaos()
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func saveCurrentMode() async {
        do {
            let outcome = try await client.saveCurrentMode()
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func saveAll() async {
        do {
            let outcome = try await client.saveAll()
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func undo() async {
        do {
            let outcome = try await client.undo()
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func redo() async {
        do {
            let outcome = try await client.redo()
            await refreshActiveScene()
            showStatusToast(outcome.message)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func confirmTrash(_ project: ProjectCardSummary) async {
        do {
            _ = try await client.removeProjectToTrash(bundleDir: project.bundleDir)
            showStatusToast("Moved \(project.name) to Trash")
            projectPendingTrash = nil
            if selectedProject == project { selectedProject = nil }
            let projData = try await client.listProjects()
            projects = projData.projects
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func loadThumbnail(for item: AssetSearchItem) async -> NSImage? {
        if let cached = thumbCache[item.id] { return cached }
        guard let path = await client.assetPicture(item), let image = NSImage(contentsOfFile: path) else {
            return nil
        }
        thumbCache[item.id] = image
        return image
    }

    func countForTab(_ tab: AssetTab) -> Int {
        guard let s = catalogSummary else { return 0 }
        switch tab {
        case .objects: return s.objectsCount
        case .materials: return s.materialsCount
        case .textures: return s.texturesCount
        case .decals: return s.decalsCount
        }
    }
}
