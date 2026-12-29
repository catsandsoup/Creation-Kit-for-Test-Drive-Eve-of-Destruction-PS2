import Foundation

extension StudioAppModel {
    func startLivePolling() {
        livePollTask?.cancel()
        livePollTask = Task { [weak self] in
            var tick = 0
            while !Task.isCancelled {
                if tick % 4 == 0 {
                    await self?.pollLiveStatus()
                }
                await self?.pollLiveCarsIfSceneView()
                tick &+= 1
                try? await Task.sleep(for: .milliseconds(160))
            }
        }
    }

    func pollLiveCarsIfSceneView() async {
        guard liveStatus?.connected == true, liveStatus?.simMode != .drive else { return }
        if let cars = try? await client.liveQueryRaceCars() {
            self.liveCars = cars
        }
    }

    func pollLiveStatus() async {
        do {
            let status = try await client.livePollStatus()
            self.liveStatus = status
            if status.connected, !hasSeededLiveCamera, let camPos = status.cameraPos, camPos.count >= 3 {
                hasSeededLiveCamera = true
                freecamPose.pos = [camPos[0], max(camPos[1], 4.0), camPos[2]]
                cameraSyncToken &+= 1
            }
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
            showStatusToast("Relaunched eod — re-syncing scene deltas...")
            Task { [weak self] in
                try? await Task.sleep(for: .seconds(2))
                await self?.resyncSceneToLiveEod()
            }
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func flushPendingDeltasIfLive() async {
        guard liveStatus?.connected == true else { return }
        if let report = try? await client.liveFlushDeltas() {
            lastDeltaSync = report
        }
    }

    func resyncSceneToLiveEod() async {
        guard liveStatus?.connected == true else { return }
        if let report = try? await client.liveResyncScene() {
            lastDeltaSync = report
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
