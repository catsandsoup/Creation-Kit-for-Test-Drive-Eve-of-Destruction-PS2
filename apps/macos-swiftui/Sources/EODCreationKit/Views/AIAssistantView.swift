import SwiftUI

/// Asks from the toolbar; the answer comes in the pane. ledger: PLAT-AGENT-01
struct AIQuickPromptPopover: View {
    @Bindable var assistant: AssistantModel
    let selected: UInt64?
    @Binding var isPresented: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("Ask the Assistant", systemImage: "sparkles").font(.headline)
            TextField("Add 6 hay bales along the inside of the next corner", text: $assistant.draft, axis: .vertical)
                .lineLimit(2...5)
                .textFieldStyle(.roundedBorder)
                .onSubmit(send)
            HStack {
                Button("Open Chat") {
                    assistant.paneShown = true
                    isPresented = false
                }
                Spacer()
                Button("Send", action: send)
                    .buttonStyle(.borderedProminent)
                    .tint(.orange)
                    .disabled(!assistant.canSend)
            }
        }
        .padding(14)
        .frame(width: 340)
    }

    private func send() {
        guard assistant.canSend else { return }
        assistant.paneShown = true
        isPresented = false
        Task { await assistant.send(selected: selected) }
    }
}

/// The chat beside the picture. ledger: PLAT-AGENT-01
struct AIAssistantSidePane: View {
    @Bindable var assistant: AssistantModel
    let selected: UInt64?
    let selectedName: String?
    @State private var dropping = false
    @State private var choosing = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            if assistant.items.isEmpty { welcome } else { chat }
            Divider()
            composer
        }
        .frame(width: 320)
        .background(.regularMaterial)
        .overlay {
            if dropping {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(.orange, style: StrokeStyle(lineWidth: 2, dash: [6]))
                    .padding(6)
                    .allowsHitTesting(false)
            }
        }
        .dropDestination(for: URL.self) { urls, _ in
            assistant.give(urls)
            return true
        } isTargeted: { dropping = $0 }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.item, .folder], allowsMultipleSelection: true) { result in
            if case .success(let urls) = result { assistant.give(urls) }
        }
    }

    private var header: some View {
        HStack(spacing: 8) {
            Label("Assistant", systemImage: "sparkles").font(.headline)
            Spacer()
            if assistant.chatApps.count > 1 {
                Picker("Assistant", selection: $assistant.provider) {
                    ForEach(assistant.chatApps, id: \.provider) { Text($0.provider.name).tag($0.provider) }
                }
                .labelsHidden()
                .fixedSize()
                .disabled(assistant.busy)
            }
            Menu {
                Button("New Chat", systemImage: "square.and.pencil") { Task { await assistant.clear() } }
                    .disabled(assistant.items.isEmpty)
                Section("Edit this track from another app") {
                    ForEach(assistant.apps.filter(\.found), id: \.provider) { app in
                        Button(app.connected ? "\(app.provider.name) Is Connected" : "Connect \(app.provider.name)",
                               systemImage: app.connected ? "checkmark" : "link") {
                            Task { await assistant.connect(app.provider) }
                        }
                        .disabled(app.connected)
                    }
                }
            } label: {
                Image(systemName: "ellipsis.circle")
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .help("New chat, or connect another app")
            Button { assistant.paneShown = false } label: { Image(systemName: "xmark") }
                .buttonStyle(.plain)
                .help("Close the assistant")
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }

    private var welcome: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if assistant.chatApps.isEmpty {
                    Text("Install Claude Code or Codex and sign in to it once. The assistant then works here with your own subscription.")
                        .foregroundStyle(.secondary)
                } else {
                    Text("Say what you want. You see every change in the running game, and can take it all back with one click.")
                        .foregroundStyle(.secondary)
                    ForEach(AssistantModel.starters, id: \.self) { text in
                        Button { assistant.draft = text } label: {
                            Text(text)
                                .multilineTextAlignment(.leading)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(10)
                                .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    Text("It works through your own \(assistant.provider.name) sign-in and uses that subscription.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .font(.callout)
            .padding(12)
        }
        .frame(maxHeight: .infinity)
    }

    private var chat: some View {
        ScrollViewReader { scroll in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 8) {
                    ForEach(assistant.items) { ChatRow(item: $0) }
                    if assistant.busy {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.small)
                            Text("Working").font(.caption).foregroundStyle(.secondary)
                        }
                    }
                    Color.clear.frame(height: 1).id("end")
                }
                .padding(12)
            }
            .defaultScrollAnchor(.bottom)
            .onChange(of: assistant.items) {
                withAnimation(reduceMotion ? nil : .smooth(duration: 0.2)) { scroll.scrollTo("end", anchor: .bottom) }
            }
        }
        .frame(maxHeight: .infinity)
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            if assistant.undoable > 0 {
                Button {
                    Task { await assistant.undoChanges() }
                } label: {
                    Label("Undo These Changes", systemImage: "arrow.uturn.backward").frame(maxWidth: .infinity)
                }
                .help("Takes back everything the last request changed")
            }
            if let note = assistant.note {
                Text(note)
                    .font(.caption)
                    .foregroundStyle(assistant.noteIsProblem ? AnyShapeStyle(.red) : AnyShapeStyle(.secondary))
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            ForEach(assistant.files, id: \.self) { file in
                HStack(spacing: 6) {
                    Image(systemName: file.hasDirectoryPath ? "folder" : "doc")
                    Text(file.lastPathComponent).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Button { assistant.files.removeAll { $0 == file } } label: { Image(systemName: "xmark.circle.fill") }
                        .buttonStyle(.plain)
                        .foregroundStyle(.secondary)
                        .help("Do not give this file")
                }
                .font(.caption)
            }
            if let selectedName {
                Label("About \(selectedName)", systemImage: "scope").font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            HStack(alignment: .bottom, spacing: 8) {
                Button { choosing = true } label: { Image(systemName: "paperclip") }
                    .buttonStyle(.plain)
                    .padding(.bottom, 4)
                    .help("Give it files, such as a map from another game. You can also drop them here.")
                TextField("Ask for a change", text: $assistant.draft, axis: .vertical)
                    .lineLimit(1...6)
                    .textFieldStyle(.roundedBorder)
                    .onSubmit(send)
                if assistant.busy {
                    Button { Task { await assistant.stop() } } label: { Image(systemName: "stop.fill") }
                        .help("Stop")
                } else {
                    Button(action: send) { Image(systemName: "arrow.up") }
                        .buttonStyle(.borderedProminent)
                        .tint(.orange)
                        .disabled(!assistant.canSend)
                        .help("Send")
                }
            }
        }
        .padding(12)
    }

    private func send() {
        Task { await assistant.send(selected: selected) }
    }
}

private struct ChatRow: View {
    let item: ChatItem

    var body: some View {
        switch item.who {
        case .person:
            Text(item.text)
                .textSelection(.enabled)
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(.orange.opacity(0.22), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .frame(maxWidth: .infinity, alignment: .trailing)
                .padding(.leading, 36)
        case .assistant:
            Text(Self.styled(item.text))
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        case .action:
            line("checkmark.circle.fill", .green)
        case .failedAction:
            line("exclamationmark.triangle.fill", .yellow)
        case .problem:
            Label(item.text, systemImage: "xmark.octagon.fill")
                .foregroundStyle(.red)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func line(_ symbol: String, _ color: Color) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Image(systemName: symbol).foregroundStyle(color)
            Text(item.text).foregroundStyle(.secondary).lineLimit(3)
        }
        .font(.caption)
        .help(item.text)
    }

    static func styled(_ text: String) -> AttributedString {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        return (try? AttributedString(markdown: text, options: options)) ?? AttributedString(text)
    }
}
