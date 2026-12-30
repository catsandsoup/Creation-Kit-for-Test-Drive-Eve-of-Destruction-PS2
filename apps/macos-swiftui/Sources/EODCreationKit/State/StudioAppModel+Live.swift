import Foundation

extension StudioAppModel {
    private static let resyncTries = 5

    func startLivePolling() {
        livePollTask?.cancel()
        livePollTask = Task { [weak self] in
            while !Task.isCancelled {
                await self?.pollLiveStatus()
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
    }

    /// Assistants edit through the core, so the lists and the Inspector follow them here.
    func startAssistant() {
        assistant.trackChanged = { [weak self] in
            guard self?.activeScene != nil else { return }
            await self?.refreshActiveScene()
        }
        assistant.start()
    }

    func pollLiveStatus() async {
        guard let status = try? await client.livePollStatus() else { return }
        liveStatus = status
        // Every online race starts with the track as the game knows it.
        if status.lobby != nil, !status.connected { gameHasScene = false }
        guard status.connected, !gameHasScene, activeScene != nil else { return }
        gameHasScene = true
        await resyncSceneToLiveEod()
        guard gameHasScene, status.lobby?.hosting != false else { return }
        if let camera = try? await pointer.link.run("camera").camera {
            freecamPose.pos = camera.pos
            freecamPose.yaw = camera.yaw
            freecamPose.pitch = camera.pitch
            freecamPose.fovDeg = camera.fovDeg
            viewportAspect = camera.aspect
            cameraSyncToken &+= 1
        }
        pointer.send(.select(selectedEntityId))
        applyTool()
    }

    /// Keeps the latest result, and says so when the game refused something.
    func note(_ report: DeltaSyncReport?) {
        guard let report else { return }
        lastDeltaSync = report
        if report.failedCount > 0 {
            let why = report.problems.first ?? "no reason given"
            errorBanner = "Saved in your track, but the running game did not show it: \(why)"
        }
    }

    func connectOrLaunchLiveEod() async {
        guard !isLaunchingLive else { return }
        isLaunchingLive = true
        gameHasScene = false
        defer { isLaunchingLive = false }
        do {
            let status = try await client.liveConnectOrLaunch()
            self.liveStatus = status
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func relaunchAndResyncLiveEod() async {
        gameHasScene = false
        do {
            let status = try await client.liveRelaunchAndResync()
            self.liveStatus = status
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func flushPendingDeltasIfLive() async {
        guard gameHasScene, liveStatus?.connected == true else { return }
        do {
            note(try await client.liveFlushDeltas())
        } catch {
            // The game may have missed part of it, so send the whole scene next time.
            gameHasScene = false
        }
    }

    func resyncSceneToLiveEod() async {
        guard liveStatus?.connected == true else { return }
        do {
            let report = try await client.liveResyncScene()
            if report.trackLoading {
                gameHasScene = false   // the next poll sends it again
                return
            }
            note(report)
            await refreshActiveScene()   // it now lists the track's own objects too
            if resyncFailures >= Self.resyncTries { errorBanner = nil }
            resyncFailures = 0
        } catch {
            // The next poll tries again; a game that is still loading may miss the first call.
            gameHasScene = false
            resyncFailures += 1
            if resyncFailures == Self.resyncTries {
                errorBanner = "The running game does not have your edits yet: \(error.localizedDescription)"
            }
        }
    }

    /// Hosts, joins, starts, ends or leaves an online race. ledger: EOD-LIVE-MP-01
    func runLobby(_ request: [String: any Sendable]) async {
        guard !lobbyBusy else { return }
        lobbyBusy = true
        defer { lobbyBusy = false }
        do {
            liveStatus = try await client.liveLobby(request)
            if liveStatus?.connected != true { gameHasScene = false }
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func toggleF4DriveMode() async {
        await showGameView(liveStatus?.simMode != .drive)
    }

    /// The Game View drives the car. The Scene View edits, with the race paused unless told otherwise.
    func showGameView(_ game: Bool) async {
        if game {
            // No outlines while driving.
            pointer.send(.leave)
            pointer.send(.select(nil))
        }
        InteractiveMetalView.takeKeys()
        await setSimMode(game ? .drive : (sceneViewRuns ? .editLive : .editPaused))
        if !game {
            streamFreecamPose(freecamPose)
            pointer.send(.select(selectedEntityId))
        }
    }

    func toggleSceneViewRuns() async {
        sceneViewRuns.toggle()
        await setSimMode(sceneViewRuns ? .editLive : .editPaused)
    }

    func setSimMode(_ mode: SimMode) async {
        do {
            let status = try await client.liveSetSimMode(mode)
            self.liveStatus = status
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func stopLiveEod() async {
        do {
            self.liveStatus = try await client.liveStop()
            gameHasScene = false
            showStatusToast("Stopped the game")
        } catch {
            errorBanner = error.localizedDescription
        }
    }
}
