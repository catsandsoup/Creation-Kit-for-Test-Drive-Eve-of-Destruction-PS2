import AppKit
import SwiftUI

/// ledger: EOD-LIVE-01
struct ViewportOverlayView: View {
    @Bindable var model: StudioAppModel
    let scene: ActiveSceneSnapshot

    var body: some View {
        let live = model.liveStatus
        let isConnected = live?.connected ?? false
        let isCrashed = live?.crashed ?? false

        ZStack {
            if isConnected || (live?.processRunning ?? false) {
                LiveMetalViewportView(
                    iosurfaceId: live?.surface.iosurfaceId,
                    frameStreamPath: live?.surface.frameStreamPath,
                    connected: isConnected
                )
            } else {
                fallbackGridBackground
            }

            VStack {
                topHudBar(live: live, isConnected: isConnected)

                if isCrashed {
                    crashRecoveryBanner(live: live)
                }

                Spacer()

                if !isConnected && (live?.processRunning ?? false) {
                    HStack(spacing: 10) {
                        ProgressView().controlSize(.small)
                        Text("Starting live Eve of Destruction viewport...")
                            .font(.caption.weight(.medium))
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(.ultraThinMaterial, in: Capsule())
                    .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
                } else if !isConnected && !isCrashed {
                    offlineCard(live: live)
                }

                Spacer()
            }
        }
    }

    private var fallbackGridBackground: some View {
        ZStack {
            LinearGradient(
                colors: [Color(white: 0.09), Color(white: 0.13)],
                startPoint: .top,
                endPoint: .bottom
            )
            Canvas { ctx, size in
                let step: CGFloat = 32
                var path = Path()
                var x: CGFloat = 0
                while x <= size.width {
                    path.move(to: CGPoint(x: x, y: 0))
                    path.addLine(to: CGPoint(x: x, y: size.height))
                    x += step
                }
                var y: CGFloat = 0
                while y <= size.height {
                    path.move(to: CGPoint(x: 0, y: y))
                    path.addLine(to: CGPoint(x: size.width, y: y))
                    y += step
                }
                ctx.stroke(path, with: .color(.white.opacity(0.045)), lineWidth: 1)
            }
        }
    }

    private func topHudBar(live: LiveSessionStatus?, isConnected: Bool) -> some View {
        HStack(spacing: 10) {
            HStack(spacing: 8) {
                Image(systemName: scene.mode.systemImage)
                    .foregroundStyle(.orange)
                Text(scene.mode.title)
                    .font(.caption.weight(.semibold))
                if scene.dirty {
                    Text("Unsaved *")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.orange)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(.ultraThinMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))

            if isConnected, let simMode = live?.simMode {
                Button {
                    Task { await model.toggleF4DriveMode() }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: simMode.systemImage)
                            .foregroundStyle(simMode == .drive ? .green : .orange)
                        Text(simMode.title)
                            .font(.caption.weight(.medium))
                        Text("F4")
                            .font(.caption2.monospaced())
                            .foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 11)
                    .padding(.vertical, 5)
                    .background(.ultraThinMaterial, in: Capsule())
                    .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
                }
                .buttonStyle(.plain)
                .help("Toggle Scene View / Game View Drive (F4)")
            }

            Spacer()

            HStack(spacing: 10) {
                if isConnected, let live {
                    Circle().fill(.green).frame(width: 7, height: 7)
                    Text(String(format: "%.0f FPS · %@", live.fps, live.rendererBackend))
                        .font(.caption.monospacedDigit())
                }
                Text("\(scene.permanentCount) Permanent")
                    .font(.caption.monospacedDigit())
                Text("·").foregroundStyle(.secondary)
                Text("\(scene.chaosCount) Chaos")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(scene.chaosCount > 0 ? .orange : .secondary)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(.ultraThinMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(.quaternary, lineWidth: 1))
        }
        .padding(14)
    }

    private func crashRecoveryBanner(live: LiveSessionStatus?) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
            Text(live?.lastError ?? "Game exited unexpectedly — your track edits are safe.")
                .font(.caption.weight(.medium))
                .lineLimit(2)
            Button("Relaunch & Re-sync") {
                Task { await model.relaunchAndResyncLiveEod() }
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)

            if let tail = live?.stderrTail, !tail.isEmpty {
                Button("Copy Error Log") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(tail.joined(separator: "\n"), forType: .string)
                    model.showStatusToast("Copied eod error log to clipboard")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(.orange.opacity(0.5), lineWidth: 1)
        )
        .padding(.horizontal, 16)
    }

    private func offlineCard(live: LiveSessionStatus?) -> some View {
        VStack(spacing: 10) {
            Image(systemName: "view.3d")
                .font(.system(size: 30, weight: .light))
                .foregroundStyle(.orange)
            Text("Live EOD Viewport Offline")
                .font(.headline)
            Text(live?.lastError ?? "Connect to eod-recomp on 127.0.0.1:47777 for live Metal viewport streaming.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
            Button {
                Task { await model.connectOrLaunchLiveEod() }
            } label: {
                Label(
                    model.isLaunchingLive ? "Starting eod..." : "Retry Launch Live eod",
                    systemImage: "play.fill"
                )
            }
            .buttonStyle(.borderedProminent)
            .disabled(model.isLaunchingLive)
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 18)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(.quaternary, lineWidth: 1)
        )
    }
}
