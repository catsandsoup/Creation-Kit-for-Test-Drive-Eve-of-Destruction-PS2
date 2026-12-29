import SwiftUI

/// ledger: WF2-START-01
struct StartScreenView: View {
    @Bindable var model: StudioAppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        NavigationSplitView {
            sidebar
        } detail: {
            detailContent
                .inspector(isPresented: $model.inspectorPresented) {
                    inspectorContent
                        .inspectorColumnWidth(min: 260, ideal: 290, max: 360)
                }
        }
        .navigationSplitViewStyle(.balanced)
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button {
                    model.openNewProject(mode: .blank)
                } label: {
                    Label("New Project", systemImage: "plus")
                }
                .keyboardShortcut("n", modifiers: .command)
                .help("Create a new Blank or Template track project (Cmd+N)")

                Button {
                    Task { await model.reindexRetailAssets() }
                } label: {
                    Label("Re-Index Disc", systemImage: "arrow.clockwise")
                }
                .disabled(model.isIndexing)
                .help("Re-scan retail archives in Rust")

                Button {
                    withAnimation(reduceMotion ? nil : .snappy(duration: 0.22)) {
                        model.inspectorPresented.toggle()
                    }
                } label: {
                    Label("Inspector", systemImage: "sidebar.right")
                }
                .keyboardShortcut("i", modifiers: [.command, .option])
                .help("Toggle Inspector (Cmd+Option+I)")
            }
        }
        .sheet(isPresented: $model.showNewProjectSheet) {
            NewProjectSheet(model: model, initialMode: model.newProjectMode)
        }
        .confirmationDialog(
            "Move Project to Trash?",
            isPresented: Binding(
                get: { model.projectPendingTrash != nil },
                set: { if !$0 { model.projectPendingTrash = nil } }
            ),
            presenting: model.projectPendingTrash
        ) { project in
            Button("Move to Trash", role: .destructive) {
                Task { await model.confirmTrash(project) }
            }
            Button("Cancel", role: .cancel) {
                model.projectPendingTrash = nil
            }
        } message: { project in
            Text("Move \"\(project.name)\" (\(project.bundleDir)) to Trash? You can restore it from Trash later.")
        }
    }

    private var sidebar: some View {
        List(selection: $model.selectedSection) {
            Section("Creation Kit") {
                ForEach(SidebarSection.allCases) { section in
                    Label(section.title, systemImage: section.systemImage)
                        .tag(section)
                }
            }

            if !model.projects.isEmpty {
                Section("Recent") {
                    ForEach(model.projects.prefix(6)) { project in
                        Button {
                            model.selectedProject = project
                            model.selectedSection = .myProjects
                            withAnimation(reduceMotion ? nil : .snappy(duration: 0.22)) {
                                model.inspectorPresented = true
                            }
                        } label: {
                            Label(project.name, systemImage: "clock")
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            Section("Retail Disc") {
                retailStatusCard
            }
        }
        .listStyle(.sidebar)
        .tint(.orange)
        .navigationSplitViewColumnWidth(min: 210, ideal: 235, max: 280)
    }

    @ViewBuilder
    private var detailContent: some View {
        VStack(spacing: 0) {
            if let err = model.errorBanner {
                bannerPill(text: err, isError: true) { model.errorBanner = nil }
            } else if let status = model.statusBanner {
                bannerPill(text: status, isError: false) { model.statusBanner = nil }
            }

            switch model.selectedSection {
            case .home:
                homeDetail
            case .myProjects:
                myProjectsDetail
            case .assetLibrary:
                AssetLibraryView(model: model)
            }
        }
    }

    private var homeDetail: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                heroHeader

                VStack(alignment: .leading, spacing: 12) {
                    Text("Create New Project")
                        .font(.title3.weight(.semibold))

                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: 260, maximum: 380), spacing: 16)],
                        spacing: 16
                    ) {
                        actionCard(
                            title: "Blank Track",
                            subtitle: "Unbounded sandbox starting from a 1, 5, or 10 km ground plane",
                            systemImage: "square.grid.3x3.topleft.filled"
                        ) {
                            model.openNewProject(mode: .blank)
                        }

                        actionCard(
                            title: "From Retail Template",
                            subtitle: "\(model.templates.count) retail Eve of Destruction tracks ready to remix",
                            systemImage: "map.fill"
                        ) {
                            model.openNewProject(mode: .template(model.templates.first))
                        }
                    }
                }

                if !model.templates.isEmpty {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack {
                            Text("Retail Track Templates")
                                .font(.title3.weight(.semibold))
                            Spacer()
                            Text("\(model.templates.count) tracks")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .monospacedDigit()
                        }

                        LazyVGrid(
                            columns: [GridItem(.adaptive(minimum: 195, maximum: 260), spacing: 12)],
                            spacing: 12
                        ) {
                            ForEach(model.templates) { tpl in
                                templateCard(tpl)
                            }
                        }
                    }
                }
            }
            .padding(24)
        }
    }

    private var myProjectsDetail: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("My Projects")
                            .font(.title2.weight(.semibold))
                        Text(model.projectsDir)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("New Project") {
                        model.openNewProject(mode: .blank)
                    }
                    .buttonStyle(.borderedProminent)
                }

                if model.projects.isEmpty {
                    ContentUnavailableView(
                        "No Projects Yet",
                        systemImage: "folder.badge.plus",
                        description: Text("Create a Blank Track or start from any of the 15 retail Eve of Destruction templates.")
                    )
                    .padding(.top, 48)
                } else {
                    LazyVGrid(
                        columns: [GridItem(.adaptive(minimum: 250, maximum: 340), spacing: 14)],
                        spacing: 14
                    ) {
                        ForEach(model.projects) { project in
                            projectCard(project)
                        }
                    }
                }
            }
            .padding(24)
        }
    }

    private var heroHeader: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("TEST DRIVE: EVE OF DESTRUCTION")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.orange)
                .tracking(1.1)
            Text("Creation Kit")
                .font(.largeTitle.weight(.bold))
            Text("Build tracks, remix all 15 retail environments, and browse every indexed model, sky, vehicle, and texture 24/7.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .frame(maxWidth: 620, alignment: .leading)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(22)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(.quaternary, lineWidth: 1)
        )
    }

    private func actionCard(
        title: String,
        subtitle: String,
        systemImage: String,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Image(systemName: systemImage)
                    .font(.title2)
                    .foregroundStyle(.orange)
                    .frame(width: 40, height: 40)
                    .background(.orange.opacity(0.14), in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.headline)
                        .foregroundStyle(.primary)
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.leading)
                }
                Spacer(minLength: 0)
            }
            .padding(16)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(.quaternary, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
    }

    private func templateCard(_ tpl: RetailTrackTemplate) -> some View {
        let modelWord = tpl.modelCount == 1 ? "model" : "models"
        let texWord = tpl.textureCount == 1 ? "texture" : "textures"
        return Button {
            model.openNewProject(mode: .template(tpl))
        } label: {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text(tpl.displayName)
                        .font(.headline)
                        .foregroundStyle(.primary)
                    Spacer()
                    Text(tpl.stem)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                }
                Text("\(tpl.modelCount) \(modelWord) · \(tpl.textureCount) \(texWord)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
            .padding(12)
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(.quaternary, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
    }

    private func projectCard(_ project: ProjectCardSummary) -> some View {
        let isSelected = model.selectedProject == project
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(project.name)
                    .font(.headline)
                Spacer()
                Text("v\(project.version)")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            if !project.description.isEmpty {
                Text(project.description)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
            }
            HStack {
                Text("\(project.author) · \(project.trackCount) track\(project.trackCount == 1 ? "" : "s")")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
                Spacer()
                Button("Open") {
                    Task { await model.openProject(project) }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)

                Button(role: .destructive) {
                    model.projectPendingTrash = project
                } label: {
                    Image(systemName: "trash")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .help("Move project to Trash")
            }
        }
        .padding(14)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(isSelected ? Color.orange.opacity(0.75) : Color.secondary.opacity(0.2), lineWidth: isSelected ? 1.5 : 1)
        )
        .onTapGesture {
            model.selectedProject = project
            withAnimation(reduceMotion ? nil : .snappy(duration: 0.22)) {
                model.inspectorPresented = true
            }
        }
    }

    private var retailStatusCard: some View {
        VStack(alignment: .leading, spacing: 6) {
            if model.isIndexing {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("Indexing disc...")
                        .font(.caption)
                }
            } else if let s = model.catalogSummary, s.indexed {
                Label("\(s.archivesScanned) archives indexed", systemImage: "checkmark.circle.fill")
                    .font(.caption.weight(.medium))
                    .foregroundStyle(.green)
                    .monospacedDigit()
                Text("\(s.objectsCount) objects · \(s.texturesCount) textures")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            } else if let status = model.retailStatus, status.discValid {
                Text("Disc detected (\(status.trkCount) tracks)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            } else {
                Label("Retail disc not linked", systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(.orange)
            }
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder
    private var inspectorContent: some View {
        if model.selectedSection == .assetLibrary, let item = model.selectedAsset {
            Form {
                Section("Asset") {
                    LabeledContent("Name", value: item.name)
                    LabeledContent("Tab", value: item.tab.title)
                    LabeledContent("Category", value: item.category)
                    LabeledContent("Detail", value: item.detail)
                }
                Section("Retail Source") {
                    LabeledContent("Archive", value: item.archiveRel)
                    Text(item.key)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
            }
            .formStyle(.grouped)
        } else if let proj = model.selectedProject {
            Form {
                Section("Project") {
                    LabeledContent("Name", value: proj.name)
                    LabeledContent("Slug", value: proj.slug)
                    LabeledContent("Author", value: proj.author)
                    LabeledContent("Version", value: proj.version)
                    LabeledContent("Tracks", value: "\(proj.trackCount)")
                }
                Section("Bundle") {
                    Text(proj.bundleDir)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
            }
            .formStyle(.grouped)
        } else {
            ContentUnavailableView(
                "Inspector",
                systemImage: "sidebar.right",
                description: Text("Select a project or retail asset to inspect its metadata.")
            )
        }
    }

    private func bannerPill(text: String, isError: Bool, dismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            Image(systemName: isError ? "exclamationmark.octagon.fill" : "checkmark.circle.fill")
                .foregroundStyle(isError ? .red : .green)
            Text(text)
                .font(.caption)
                .lineLimit(2)
            Spacer()
            Button(action: dismiss) {
                Image(systemName: "xmark")
                    .font(.caption2)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(.ultraThinMaterial)
    }
}
