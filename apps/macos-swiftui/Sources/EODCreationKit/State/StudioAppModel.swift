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
    private let client = StudioClient()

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

    var showNewProjectSheet: Bool = false
    var newProjectMode: NewProjectInitialMode = .blank
    var projectPendingTrash: ProjectCardSummary?

    var isIndexing: Bool = false
    var statusBanner: String?
    var errorBanner: String?

    private var searchTask: Task<Void, Never>?
    private var bannerDismissTask: Task<Void, Never>?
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
            selectedSection = .myProjects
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
            showStatusToast("Opened \(project.name)")
            errorBanner = nil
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
        guard let arc = item.thumbArchiveRel, let member = item.thumbMember else {
            return nil
        }
        let cacheKey = "\(arc)::\(member)"
        if let cached = thumbCache[cacheKey] {
            return cached
        }
        do {
            let pngPath = try await client.textureThumbnail(archiveRel: arc, member: member)
            if let img = NSImage(contentsOfFile: pngPath) {
                thumbCache[cacheKey] = img
                return img
            }
        } catch {
            return nil
        }
        return nil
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
