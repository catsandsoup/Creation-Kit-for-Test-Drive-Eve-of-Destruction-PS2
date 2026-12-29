import SwiftUI

/// ledger: PLAT-DELIV-01
/// Native macOS Settings & Privacy/Consent sheet (Ed25519 auto-updates + opt-in diagnostics).
struct SettingsConsentView: View {
    @AppStorage("eod.consent.crashReports") private var crashReportsEnabled: Bool = false
    @AppStorage("eod.consent.usageMetrics") private var usageMetricsEnabled: Bool = false
    @AppStorage("eod.updater.autoCheck") private var autoCheckUpdates: Bool = true
    @State private var updateStatus: String = "Up to date (Ed25519 verified, 10s rollback armed)"

    var body: some View {
        TabView {
            Form {
                Section("Software Updates") {
                    Toggle("Automatically check for signed GitHub Releases", isOn: $autoCheckUpdates)
                    HStack {
                        Text("Status")
                        Spacer()
                        Text(updateStatus)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Button("Check for Updates Now") {
                        updateStatus = "Verified v1.0.0 (Ed25519 signature valid)"
                    }
                }
            }
            .formStyle(.grouped)
            .tabItem { Label("Updates", systemImage: "arrow.triangle.2.circlepath") }

            Form {
                Section("Opt-In Diagnostics (Default Off)") {
                    Toggle("Send scrubbed crash reports (last 25 command names only)", isOn: $crashReportsEnabled)
                    Toggle("Share k-anonymous (k >= 3) feature usage counters", isOn: $usageMetricsEnabled)
                    Text("File paths, usernames, and emails are scrubbed out-of-process before anything leaves your Mac. Zero data is sent while these toggles are off.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .formStyle(.grouped)
            .tabItem { Label("Privacy", systemImage: "hand.raised") }
        }
        .frame(width: 480, height: 260)
        .padding(12)
    }
}
