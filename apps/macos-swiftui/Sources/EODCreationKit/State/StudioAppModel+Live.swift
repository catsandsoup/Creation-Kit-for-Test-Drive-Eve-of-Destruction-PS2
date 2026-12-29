import Foundation

extension StudioAppModel {
    func startLivePolling() {
        livePollTask?.cancel()
        livePollTask = Task { [weak self] in
            while !Task.isCancelled {
                await self?.pollLiveStatus()
                try? await Task.sleep(for: .milliseconds(750))
            }
        }
    }

    func pollLiveStatus() async {
        do {
            let status = try await client.livePollStatus()
            self.liveStatus = status
        } catch {
            // Non-fatal background poll
        }
    }

    func connectOrLaunchLiveEod() async {
        guard !isLaunchingLive else { return }
        isLaunchingLive = true
        defer { isLaunchingLive = false }
        do {
            let status = try await client.liveConnectOrLaunch()
            self.liveStatus = status
            showStatusToast(
                status.connected
                    ? "Connected to live eod"
                    : "Launched eod — waiting for Live Link..."
            )
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func relaunchAndResyncLiveEod() async {
        do {
            let status = try await client.liveRelaunchAndResync()
            self.liveStatus = status
            showStatusToast("Relaunched eod — re-syncing viewport...")
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func toggleF4DriveMode() async {
        let current = liveStatus?.simMode ?? .editLive
        let next: SimMode = (current == .drive) ? .editLive : .drive
        await setSimMode(next)
    }

    func setSimMode(_ mode: SimMode) async {
        do {
            let status = try await client.liveSetSimMode(mode)
            self.liveStatus = status
            showStatusToast("Switched to \(mode.title)")
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func stopLiveEod() async {
        do {
            self.liveStatus = try await client.liveStop()
            showStatusToast("Stopped live eod session")
        } catch {
            errorBanner = error.localizedDescription
        }
    }
}
