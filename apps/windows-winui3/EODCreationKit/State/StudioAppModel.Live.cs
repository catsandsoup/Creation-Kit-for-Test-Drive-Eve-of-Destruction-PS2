using EODCreationKit.Bridge;

namespace EODCreationKit.State;

public sealed partial class StudioAppModel
{
    private const int ResyncTries = 5;

    public void StartLivePolling()
    {
        _livePollCts?.Cancel();
        var cts = new CancellationTokenSource();
        _livePollCts = cts;
        _ = Task.Run(async () =>
        {
            while (!cts.Token.IsCancellationRequested)
            {
                await PollLiveStatusAsync();
                try { await Task.Delay(500, cts.Token); }
                catch (OperationCanceledException) { return; }
            }
        });
    }

    public void StartAssistant()
    {
        Assistant.TrackChanged = async () =>
        {
            if (ActiveScene is not null)
            {
                await RefreshActiveSceneAsync();
            }
        };
        Assistant.Start();
    }

    public async Task PollLiveStatusAsync()
    {
        LiveSessionStatus status;
        try
        {
            status = await Client.LivePollStatusAsync();
        }
        catch
        {
            return;
        }

        Dispatcher.Post(() => LiveStatus = status);
        if (status.Lobby is not null && !status.Connected)
        {
            _gameHasScene = false;
        }
        if (!status.Connected || _gameHasScene || ActiveScene is null) return;

        _gameHasScene = true;
        await ResyncSceneToLiveEodAsync();
        if (!_gameHasScene || status.Lobby?.Hosting == false) return;

        try
        {
            if ((await Pointer.Link.RunAsync("camera")).Camera is { } camera)
            {
                Dispatcher.Post(() =>
                {
                    FreecamPose = new FreecamPose(camera.Pos, camera.Yaw, camera.Pitch, camera.FovDeg, FreecamPose.MoveSpeed);
                    ViewportAspect = camera.Aspect;
                    CameraSyncToken++;
                });
            }
        }
        catch { }

        Pointer.Send(new ViewportPointer.Step.Select(SelectedEntityId));
        ApplyTool();
    }

    public void NoteReport(DeltaSyncReport? report)
    {
        if (report is null) return;
        LastDeltaSync = report;
        if (report.FailedCount > 0)
        {
            string why = report.Problems.FirstOrDefault() ?? "no reason given";
            ErrorBanner = $"Saved in your track, but the running game did not show it: {why}";
        }
    }

    public async Task ConnectOrLaunchLiveEodAsync()
    {
        if (IsLaunchingLive) return;
        IsLaunchingLive = true;
        _gameHasScene = false;
        try
        {
            LiveStatus = await Client.LiveConnectOrLaunchAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
        finally
        {
            IsLaunchingLive = false;
        }
    }

    public async Task RelaunchAndResyncLiveEodAsync()
    {
        _gameHasScene = false;
        try
        {
            LiveStatus = await Client.LiveRelaunchAndResyncAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task FlushPendingDeltasIfLiveAsync()
    {
        if (!_gameHasScene || LiveStatus?.Connected != true) return;
        try
        {
            NoteReport(await Client.LiveFlushDeltasAsync());
        }
        catch
        {
            _gameHasScene = false;
        }
    }

    public async Task ResyncSceneToLiveEodAsync()
    {
        if (LiveStatus?.Connected != true) return;
        try
        {
            var report = await Client.LiveResyncSceneAsync();
            if (report.TrackLoading)
            {
                _gameHasScene = false;
                return;
            }
            NoteReport(report);
            await RefreshActiveSceneAsync();
            if (_resyncFailures >= ResyncTries) ErrorBanner = null;
            _resyncFailures = 0;
        }
        catch (Exception ex)
        {
            _gameHasScene = false;
            _resyncFailures++;
            if (_resyncFailures == ResyncTries)
            {
                ErrorBanner = $"The running game does not have your edits yet: {ex.Message}";
            }
        }
    }

    /// Hosts, joins, starts, ends or leaves an online race.
    /// ledger: EOD-LIVE-MP-01
    public async Task RunLobbyAsync(Dictionary<string, object?> request)
    {
        if (LobbyBusy) return;
        LobbyBusy = true;
        try
        {
            LiveStatus = await Client.LiveLobbyAsync(request);
            if (LiveStatus?.Connected != true) _gameHasScene = false;
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
        finally
        {
            LobbyBusy = false;
        }
    }

    public Task ToggleF4DriveModeAsync() =>
        ShowGameViewAsync(LiveStatus?.SimMode != SimMode.Drive);

    public async Task ShowGameViewAsync(bool game)
    {
        if (game)
        {
            Pointer.Send(new ViewportPointer.Step.Leave());
            Pointer.Send(new ViewportPointer.Step.Select(null));
        }
        FocusViewportRequested();
        await SetSimModeAsync(game ? SimMode.Drive : (SceneViewRuns ? SimMode.EditLive : SimMode.EditPaused));
        if (!game)
        {
            StreamFreecamPose(FreecamPose);
            Pointer.Send(new ViewportPointer.Step.Select(SelectedEntityId));
        }
    }

    public Task ToggleSceneViewRunsAsync()
    {
        SceneViewRuns = !SceneViewRuns;
        return SetSimModeAsync(SceneViewRuns ? SimMode.EditLive : SimMode.EditPaused);
    }

    public async Task SetSimModeAsync(SimMode mode)
    {
        try
        {
            LiveStatus = await Client.LiveSetSimModeAsync(mode);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task StopLiveEodAsync()
    {
        try
        {
            LiveStatus = await Client.LiveStopAsync();
            _gameHasScene = false;
            ShowStatusToast("Stopped the game");
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }
}
