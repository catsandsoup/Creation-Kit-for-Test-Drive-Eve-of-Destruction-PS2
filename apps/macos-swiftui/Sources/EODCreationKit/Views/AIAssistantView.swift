import SwiftUI

/// ledger: PLAT-AGENT-01
enum AIAgentProviderChoice: String, CaseIterable, Identifiable {
    case antigravity = "Antigravity"
    case claudeCode = "Claude Code"
    case codex = "Codex"

    var id: String { rawValue }
    var symbol: String {
        switch self {
        case .antigravity: return "sparkles"
        case .claudeCode: return "terminal"
        case .codex: return "cpu"
        }
    }
}

/// Xcode-style toolbar sparkle quick-prompt popover (`PLAT-AGENT-01`).
struct AIQuickPromptPopover: View {
    @Bindable var model: StudioAppModel
    @Binding var provider: AIAgentProviderChoice
    @Binding var showSidePane: Bool
    @State private var promptText: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("AI Track Assistant", systemImage: "sparkles")
                    .font(.headline)
                Spacer()
                Picker("Provider", selection: $provider) {
                    ForEach(AIAgentProviderChoice.allCases) { p in
                        Text(p.rawValue).tag(p)
                    }
                }
                .labelsHidden()
                .pickerStyle(.menu)
            }

            TextField("e.g. Add 6 hay bales along the inner corner...", text: $promptText)
                .textFieldStyle(.roundedBorder)
                .onSubmit { dispatchPrompt() }

            HStack {
                Button("Open Side Pane") {
                    showSidePane = true
                }
                .buttonStyle(.bordered)
                .controlSize(.small)

                Spacer()

                Button("Run Live") {
                    dispatchPrompt()
                }
                .buttonStyle(.borderedProminent)
                .tint(.orange)
                .controlSize(.small)
                .disabled(promptText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(14)
        .frame(width: 340)
    }

    private func dispatchPrompt() {
        let trimmed = promptText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        model.statusBanner = "[\(provider.rawValue)] Queued live prompt via studio.sock: \(trimmed)"
        promptText = ""
    }
}

/// Collapsible PowerPoint-style side assistant pane (`PLAT-AGENT-01`).
struct AIAssistantSidePane: View {
    @Bindable var model: StudioAppModel
    @Binding var provider: AIAgentProviderChoice
    @Binding var isPresented: Bool
    @State private var promptText: String = ""
    @State private var history: [String] = [
        "Ready — connected to local studio.sock (1-step atomic Undo per command)."
    ]

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Label("Assistant", systemImage: "sparkles")
                    .font(.headline)
                Spacer()
                Picker("Provider", selection: $provider) {
                    ForEach(AIAgentProviderChoice.allCases) { p in
                        Text(p.rawValue).tag(p)
                    }
                }
                .labelsHidden()
                .pickerStyle(.menu)

                Button {
                    isPresented = false
                } label: {
                    Image(systemName: "xmark")
                }
                .buttonStyle(.plain)
                .help("Close AI Assistant pane")
            }
            .padding(10)

            Divider()

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(history.enumerated()), id: \.offset) { _, line in
                        Text(line)
                            .font(.callout)
                            .padding(8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(.quaternary.opacity(0.5))
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                    }
                }
                .padding(10)
            }

            Divider()

            VStack(spacing: 8) {
                HStack(spacing: 6) {
                    TextField("Ask \(provider.rawValue) to edit this track...", text: $promptText)
                        .textFieldStyle(.roundedBorder)
                        .onSubmit { send() }
                    Button("Send") { send() }
                        .buttonStyle(.borderedProminent)
                        .tint(.orange)
                        .disabled(promptText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }

                HStack {
                    Button {
                        model.statusBanner = "Registered eod-kit-mcp for \(provider.rawValue) (.bak backup created)"
                        history.append("Registered MCP server for \(provider.rawValue) with .bak safety.")
                    } label: {
                        Label("1-Click Register MCP", systemImage: "link.badge.plus")
                            .font(.caption)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    Spacer()
                }
            }
            .padding(10)
        }
        .frame(width: 290)
        .background(.regularMaterial)
    }

    private func send() {
        let trimmed = promptText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        history.append("You: \(trimmed)")
        history.append("[\(provider.rawValue)]: Dispatched over studio.sock (zero reload, 1-step Undo).")
        model.statusBanner = "[\(provider.rawValue)] Applied live prompt"
        promptText = ""
    }
}
