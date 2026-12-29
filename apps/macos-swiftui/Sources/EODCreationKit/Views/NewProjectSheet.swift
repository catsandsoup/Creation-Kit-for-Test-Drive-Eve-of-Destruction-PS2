import SwiftUI

/// ledger: WF2-START-01
struct NewProjectSheet: View {
    @Bindable var model: StudioAppModel
    let initialMode: NewProjectInitialMode
    @Environment(\.dismiss) private var dismiss

    @State private var useTemplate: Bool = false
    @State private var projectName: String = "My New Mod"
    @State private var description: String = ""
    @State private var author: String = NSFullUserName().isEmpty ? "Creator" : NSFullUserName()
    @State private var version: String = "1.0.0"

    @State private var trackName: String = "Track 1"
    @State private var gameMode: String = "racing"
    @State private var weather: String = "bright_day"
    @State private var groundPreset: String = "km5"

    @State private var selectedTemplateStem: String = ""
    @State private var copyPlacedObjects: Bool = true
    @State private var copyFoliagePaint: Bool = true
    @State private var isCreating: Bool = false

    private var computedSlug: String {
        slugify(projectName)
    }

    private var computedTrackId: String {
        "\(computedSlug)__\(slugify(trackName))"
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("New Project")
                    .font(.title3.weight(.semibold))
                Spacer()
                Picker("Origin", selection: $useTemplate) {
                    Text("Blank Track").tag(false)
                    Text("From Template").tag(true)
                }
                .pickerStyle(.segmented)
                .frame(width: 240)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)

            Divider()

            Form {
                Section("Project Settings") {
                    TextField("Project Name", text: $projectName, prompt: Text("e.g. Forest Rally"))
                    TextField(
                        "Description",
                        text: $description,
                        prompt: Text("Short summary shown to other players..."),
                        axis: .vertical
                    )
                    .lineLimit(2...3)
                    TextField("Author", text: $author)
                    TextField("Version", text: $version)
                }

                Section("First Track") {
                    TextField("Track Name", text: $trackName)
                    LabeledContent("Track ID") {
                        Text(computedTrackId)
                            .font(.caption.monospaced())
                            .foregroundStyle(.secondary)
                    }

                    if useTemplate {
                        Picker("Retail Template", selection: $selectedTemplateStem) {
                            ForEach(model.templates) { tpl in
                                let unit = tpl.modelCount == 1 ? "model" : "models"
                                Text("\(tpl.displayName) (\(tpl.modelCount) \(unit))")
                                    .tag(tpl.stem)
                            }
                        }
                        Toggle("Copy Placed Objects", isOn: $copyPlacedObjects)
                        Toggle("Copy Foliage Paint Objects", isOn: $copyFoliagePaint)
                    } else {
                        Picker("Initial Ground Plane", selection: $groundPreset) {
                            Text("1 km").tag("km1")
                            Text("5 km").tag("km5")
                            Text("10 km").tag("km10")
                        }
                        Text("Starting ground plane only — world placement and expansion are unbounded.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }

                    Picker("Game Mode", selection: $gameMode) {
                        Text("Racing").tag("racing")
                        Text("Derby").tag("derby")
                    }
                    .pickerStyle(.segmented)

                    Picker("Weather", selection: $weather) {
                        Text("Bright Day").tag("bright_day")
                        Text("Overcast").tag("overcast")
                        Text("Sunset").tag("sunset")
                        Text("Night").tag("night")
                        if useTemplate {
                            Text("Same as Template").tag("same_as_template")
                        }
                    }
                }
            }
            .formStyle(.grouped)

            Divider()

            HStack {
                Button("Cancel") { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Spacer()
                Button("Create Project") {
                    Task { await submit() }
                }
                .buttonStyle(.borderedProminent)
                .disabled(isCreating || projectName.trimmingCharacters(in: .whitespaces).isEmpty)
                .keyboardShortcut(.defaultAction)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
        }
        .frame(minWidth: 560, idealWidth: 580, minHeight: 650, idealHeight: 690)
        .onAppear {
            switch initialMode {
            case .blank:
                useTemplate = false
            case .template(let tpl):
                useTemplate = true
                selectedTemplateStem = tpl?.stem ?? model.templates.first?.stem ?? ""
                if let tpl {
                    projectName = "\(tpl.displayName) Remix"
                    weather = "same_as_template"
                }
            }
            if selectedTemplateStem.isEmpty {
                selectedTemplateStem = model.templates.first?.stem ?? ""
            }
        }
    }

    private func submit() async {
        isCreating = true
        defer { isCreating = false }

        let origin: TrackOriginSpec = useTemplate
            ? .template(
                environment: selectedTemplateStem,
                route: "default",
                copyPlacedObjects: copyPlacedObjects,
                copyFoliagePaint: copyFoliagePaint
            )
            : .blank(preset: groundPreset)

        let ok = await model.createProject(
            name: projectName,
            description: description,
            author: author,
            version: version,
            trackName: trackName,
            gameMode: gameMode,
            weather: weather,
            origin: origin
        )
        if ok {
            dismiss()
        }
    }

    private func slugify(_ raw: String) -> String {
        let lower = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var out = ""
        var prevUnderscore = false
        for ch in lower {
            if ch.isASCII && (ch.isLetter || ch.isNumber) {
                out.append(ch)
                prevUnderscore = false
            } else if !prevUnderscore && !out.isEmpty {
                out.append("_")
                prevUnderscore = true
            }
        }
        while out.hasSuffix("_") { out.removeLast() }
        return out.isEmpty ? "untitled" : out
    }
}
