using EODCreationKit.Bridge;

namespace EODCreationKit.State;

public sealed partial class StudioAppModel
{
    public async Task SetViewportToolAsync(ViewportTool tool)
    {
        try
        {
            _ = await Client.SetViewportToolAsync(tool);
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task SetGizmoSpaceAsync(GizmoSpace space)
    {
        try
        {
            _ = await Client.SetGizmoSpaceAsync(space);
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task ToggleGizmoSpaceAsync()
    {
        try
        {
            var outcome = await Client.ToggleGizmoSpaceAsync();
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task ToggleSnappingAsync()
    {
        try
        {
            var outcome = await Client.ToggleSnappingAsync();
            await RefreshActiveSceneAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task UpdateSnappingAsync(
        bool? enabled = null,
        float[]? moveStep = null,
        float? rotateDeg = null,
        float[]? scaleStep = null,
        bool? forgeSnap = null)
    {
        try
        {
            _ = await Client.SetSnappingAsync(enabled, moveStep, rotateDeg, scaleStep, forgeSnap);
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public void DropSelectedToGround(bool alignNormal)
    {
        if (!SelectedEntityId.HasValue)
        {
            ShowStatusToast("Select an entity first to drop to ground");
            return;
        }
        if (LiveStatus?.Connected != true)
        {
            ShowStatusToast("The game must be running to find the ground");
            return;
        }
        Pointer.Send(new ViewportPointer.Step.DropToGround(SelectedEntityId.Value, alignNormal));
    }

    public async Task ForgeSnapSelectedToNearestAsync()
    {
        if (!SelectedEntityId.HasValue || !OverlayFrame.ForgeSnapTargetId.HasValue)
        {
            ShowStatusToast("Move entity within 1.5 m of another piece to Forge-snap");
            return;
        }
        try
        {
            var outcome = await Client.SnapEntityToForgeSocketAsync(
                SelectedEntityId.Value,
                OverlayFrame.ForgeSnapTargetId.Value,
                [0f, 0f, 0f]);
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task ClearRulerAsync()
    {
        try
        {
            var outcome = await Client.ClearRulerAsync();
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task SetViewportDisplayAsync(
        SelectionDisplayMode? selectionDisplay = null,
        ViewportProjection? projection = null)
    {
        try
        {
            _ = await Client.SetViewportDisplayAsync(selectionDisplay, projection);
            await RefreshActiveSceneAsync();
            await RefreshOverlayFrameAsync();
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public Task ToggleSelectionDisplayAsync()
    {
        var current = ActiveScene?.Viewport.SelectionDisplay ?? SelectionDisplayMode.Full;
        var next = current == SelectionDisplayMode.Full ? SelectionDisplayMode.None : SelectionDisplayMode.Full;
        return SetViewportDisplayAsync(selectionDisplay: next);
    }

    public void StreamFreecamPose(FreecamPose pose)
    {
        FreecamPose = pose;
        Client.PushFreecamPoseNow(pose.Pos, pose.Yaw, pose.Pitch);
    }

    public OverlayFrame BuildLockstepOverlay(FreecamPose pose, float aspect) =>
        ActiveScene is null
            ? OverlayFrame.Empty
            : Client.BuildOverlayFrameNow(pose, SelectedEntityId, HotHandle, MathF.Max(0.2f, aspect));

    public void SendDriveInput(bool focused, IReadOnlyList<byte> vkKeys) =>
        _ = Client.LiveSendDriveInputAsync(focused, vkKeys);

    public async Task PlaceAssetAsync(AssetSearchItem item, float u = 0.5f, float v = 0.5f, bool align = false)
    {
        if (LiveStatus?.Connected != true)
        {
            await SpawnRetailAssetAsync(item);
            return;
        }
        Pointer.Send(new ViewportPointer.Step.Place(item, u, v, align));
    }

    public async Task RefreshOverlayFrameAsync()
    {
        if (ActiveScene is null)
        {
            OverlayFrame = OverlayFrame.Empty;
            return;
        }
        try
        {
            OverlayFrame = await Client.BuildOverlayFrameAsync(
                FreecamPose,
                SelectedEntityId,
                MathF.Max(0.2f, ViewportAspect));
        }
        catch { }
    }
}
