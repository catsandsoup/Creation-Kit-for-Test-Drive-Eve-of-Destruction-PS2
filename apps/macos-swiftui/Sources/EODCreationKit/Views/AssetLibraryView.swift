import AppKit
import SwiftUI

/// ledger: EOD-RETAIL-01
struct AssetLibraryView: View {
    @Bindable var model: StudioAppModel
    var onPlaceObject: ((AssetSearchItem) -> Void)? = nil
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let columns = [GridItem(.adaptive(minimum: 144, maximum: 184), spacing: 10)]

    var body: some View {
        VStack(spacing: 0) {
            headerBar
            Divider()
            gridContent
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .onChange(of: model.activeTab) { _, _ in
            Task { await model.refreshAssetsNow() }
        }
        .onChange(of: model.assetSearchText) { _, _ in
            model.scheduleAssetSearch()
        }
        .onChange(of: model.selectedCategory) { _, _ in
            Task { await model.refreshAssetsNow() }
        }
    }

    private var headerBar: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) {
                tabPicker
                categoryFilter
                Spacer(minLength: 6)
                searchField
                matchCounter
            }
            VStack(spacing: 8) {
                HStack(spacing: 8) {
                    tabPicker
                    Spacer(minLength: 4)
                    matchCounter
                }
                HStack(spacing: 8) {
                    categoryFilter
                    Spacer(minLength: 4)
                    searchField
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background(.bar)
    }

    private var tabPicker: some View {
        Picker("Tab", selection: $model.activeTab) {
            ForEach(AssetTab.allCases) { tab in
                Text("\(tab.title) (\(model.countForTab(tab)))")
                    .monospacedDigit()
                    .tag(tab)
            }
        }
        .labelsHidden()
        .pickerStyle(.segmented)
        .fixedSize()
    }

    @ViewBuilder
    private var categoryFilter: some View {
        if model.activeTab == .objects, let cats = model.catalogSummary?.objectCategories, !cats.isEmpty {
            Menu {
                Button("All Categories") { model.selectedCategory = nil }
                Divider()
                ForEach(cats, id: \.self) { cat in
                    Button(cat) { model.selectedCategory = cat }
                }
            } label: {
                Label(model.selectedCategory ?? "All Categories", systemImage: "line.3.horizontal.decrease.circle")
                    .font(.caption)
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
        }
    }

    private var searchField: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.secondary)
            TextField("Search retail assets...", text: $model.assetSearchText)
                .textFieldStyle(.plain)
                .frame(minWidth: 130, maxWidth: 190)
            if !model.assetSearchText.isEmpty {
                Button {
                    model.assetSearchText = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .background(.ultraThinMaterial, in: Capsule())
        .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
    }

    @ViewBuilder
    private var matchCounter: some View {
        if let res = model.assetResult {
            Text("\(res.matchedCount) / \(res.totalInTab)")
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
                .fixedSize()
        }
    }

    @ViewBuilder
    private var gridContent: some View {
        if let res = model.assetResult, !res.items.isEmpty {
            ScrollView {
                LazyVGrid(columns: columns, spacing: 10) {
                    ForEach(res.items) { item in
                        AssetCardTile(
                            item: item,
                            isSelected: model.selectedAsset == item,
                            model: model,
                            onPlace: item.tab == .objects ? onPlaceObject : nil
                        )
                        .opacity(model.draggedAsset == item ? 0.45 : 1)
                        .simultaneousGesture(
                            // Not a system drag: its floating card would hide the object on the ground.
                            DragGesture(minimumDistance: 6)
                                .onChanged { _ in model.dragFromLibrary(item) }
                                .onEnded { _ in model.dropFromLibrary() },
                            including: model.isEditingTrack && (item.tab == .objects || item.key.hasPrefix("tex/")) ? .all : .subviews
                        )
                        .onTapGesture {
                            withAnimation(reduceMotion ? nil : .snappy(duration: 0.16)) {
                                model.selectedAsset = item
                                if !model.isEditingTrack {
                                    model.inspectorPresented = true
                                }
                            }
                        }
                    }
                }
                .padding(14)
            }
        } else if model.isIndexing {
            ContentUnavailableView(
                "Indexing Retail Disc...",
                systemImage: "opticaldisc",
                description: Text("Scanning all retail tracks, vehicles, skies, and textures in Rust.")
            )
        } else {
            ContentUnavailableView(
                "No Matching Assets",
                systemImage: "magnifyingglass",
                description: Text("Try clearing the search query or switching category tabs.")
            )
        }
    }
}

private struct AssetCardTile: View {
    let item: AssetSearchItem
    let isSelected: Bool
    let model: StudioAppModel
    let onPlace: ((AssetSearchItem) -> Void)?
    @State private var thumbnail: NSImage?

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            ZStack(alignment: .topTrailing) {
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(Color.black.opacity(0.28))

                if let thumbnail {
                    Image(nsImage: thumbnail)
                        .resizable()
                        .scaledToFit()
                        .padding(6)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    Image(systemName: iconForCategory(item.category, tab: item.tab))
                        .font(.system(size: 26, weight: .light))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                if let onPlace {
                    Button {
                        onPlace(item)
                    } label: {
                        Image(systemName: "plus.circle.fill")
                            .font(.callout)
                            .symbolRenderingMode(.hierarchical)
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(.orange)
                    .padding(6)
                    .help("Place \(item.name) in active scene")
                }
            }
            .frame(height: 86)

            VStack(alignment: .leading, spacing: 2) {
                Text(item.name)
                    .font(.caption.weight(.medium))
                    .lineLimit(1)
                Text(item.detail)
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
        .padding(9)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 13, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 13, style: .continuous)
                .strokeBorder(
                    isSelected ? Color.orange.opacity(0.8) : Color.secondary.opacity(0.18),
                    lineWidth: isSelected ? 1.5 : 1
                )
        )
        .task(id: item.key) {
            thumbnail = await model.loadThumbnail(for: item)
        }
    }

    private func iconForCategory(_ category: String, tab: AssetTab) -> String {
        switch tab {
        case .textures: return "photo"
        case .decals: return "sparkles.rectangle.stack"
        case .materials: return "circle.lefthalf.filled"
        case .objects:
            if category.contains("Sky") || category.contains("Skies") { return "cloud.sun" }
            if category.contains("Vehicle") { return "car.fill" }
            if category.contains("Foliage") { return "tree" }
            if category.contains("Barrier") { return "road.lanes" }
            if category.contains("Structure") { return "building.2" }
            if category.contains("Ramp") { return "triangle" }
            return "cube"
        }
    }
}
