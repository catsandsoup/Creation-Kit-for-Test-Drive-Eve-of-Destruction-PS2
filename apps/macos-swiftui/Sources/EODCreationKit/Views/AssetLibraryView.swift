import AppKit
import SwiftUI

/// ledger: EOD-RETAIL-01
struct AssetLibraryView: View {
    @Bindable var model: StudioAppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private let columns = [GridItem(.adaptive(minimum: 148, maximum: 190), spacing: 12)]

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
        HStack(spacing: 12) {
            Picker("Tab", selection: $model.activeTab) {
                ForEach(AssetTab.allCases) { tab in
                    Text("\(tab.title) (\(model.countForTab(tab)))")
                        .monospacedDigit()
                        .tag(tab)
                }
            }
            .labelsHidden()
            .pickerStyle(.segmented)
            .frame(maxWidth: 520)

            if model.activeTab == .objects, let cats = model.catalogSummary?.objectCategories, !cats.isEmpty {
                Menu {
                    Button("All Categories") { model.selectedCategory = nil }
                    Divider()
                    ForEach(cats, id: \.self) { cat in
                        Button(cat) { model.selectedCategory = cat }
                    }
                } label: {
                    Label(model.selectedCategory ?? "All Categories", systemImage: "line.3.horizontal.decrease.circle")
                }
                .menuStyle(.borderlessButton)
                .fixedSize()
            }

            Spacer(minLength: 8)

            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                TextField("Search retail assets...", text: $model.assetSearchText)
                    .textFieldStyle(.plain)
                    .frame(width: 190)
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

            if let res = model.assetResult {
                Text("\(res.matchedCount) / \(res.totalInTab)")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.bar)
    }

    @ViewBuilder
    private var gridContent: some View {
        if let res = model.assetResult, !res.items.isEmpty {
            ScrollView {
                LazyVGrid(columns: columns, spacing: 12) {
                    ForEach(res.items) { item in
                        AssetCardTile(
                            item: item,
                            isSelected: model.selectedAsset == item,
                            model: model
                        )
                        .onTapGesture {
                            withAnimation(reduceMotion ? nil : .snappy(duration: 0.16)) {
                                model.selectedAsset = item
                                model.inspectorPresented = true
                            }
                        }
                    }
                }
                .padding(16)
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
    @State private var thumbnail: NSImage?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ZStack {
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(Color.black.opacity(0.28))

                if let thumbnail {
                    Image(nsImage: thumbnail)
                        .resizable()
                        .scaledToFit()
                        .padding(6)
                } else {
                    Image(systemName: iconForCategory(item.category, tab: item.tab))
                        .font(.system(size: 28, weight: .light))
                        .foregroundStyle(.secondary)
                }
            }
            .frame(height: 92)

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
        .padding(10)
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
