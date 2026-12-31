namespace EODCreationKit.Bridge;

public sealed partial class StudioClient
{
    public Task<CommandOutcome> SetViewportToolAsync(ViewportTool tool) =>
        CallDispatchAsync(new() { ["cmd"] = "set_viewport_tool", ["tool"] = tool.WireValue() });

    public Task<CommandOutcome> SetGizmoSpaceAsync(GizmoSpace space) =>
        CallDispatchAsync(new() { ["cmd"] = "set_gizmo_space", ["space"] = space.WireValue() });

    public Task<CommandOutcome> ToggleGizmoSpaceAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "toggle_gizmo_space" });

    public Task<CommandOutcome> SetSnappingAsync(
        bool? enabled = null,
        float[]? moveStep = null,
        float? rotateDeg = null,
        float[]? scaleStep = null,
        bool? forgeSnap = null)
    {
        var body = new Dictionary<string, object?> { ["cmd"] = "set_snapping" };
        if (enabled.HasValue) body["enabled"] = enabled.Value;
        if (moveStep is not null) body["move_step"] = moveStep;
        if (rotateDeg.HasValue) body["rotate_deg"] = rotateDeg.Value;
        if (scaleStep is not null) body["scale_step"] = scaleStep;
        if (forgeSnap.HasValue) body["forge_snap"] = forgeSnap.Value;
        return CallDispatchAsync(body);
    }

    public Task<CommandOutcome> ToggleSnappingAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "toggle_snapping" });

    public Task<CommandOutcome> SnapEntityToForgeSocketAsync(
        ulong entityId,
        ulong targetEntityId,
        float[] offsetLocal) =>
        CallDispatchAsync(new()
        {
            ["cmd"] = "snap_entity_to_forge_socket",
            ["entity_id"] = entityId,
            ["target_entity_id"] = targetEntityId,
            ["offset_local"] = offsetLocal,
        });

    public Task<CommandOutcome> ClearRulerAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "clear_ruler" });

    public Task<CommandOutcome> SetViewportDisplayAsync(
        SelectionDisplayMode? selectionDisplay = null,
        ViewportProjection? projection = null)
    {
        var body = new Dictionary<string, object?> { ["cmd"] = "set_viewport_display" };
        if (selectionDisplay.HasValue) body["selection_display"] = selectionDisplay.Value.WireValue();
        if (projection.HasValue) body["projection"] = projection.Value.WireValue();
        return CallDispatchAsync(body);
    }

    /// Wait-free single-slot latest-pose push (<1 µs in Rust; never queues Tasks or blocks on TCP).
    public void PushFreecamPoseNow(float[] pos, float yaw, float pitch)
    {
        if (_handle == IntPtr.Zero) return;
        string json = StudioJson.SerializeObject(new Dictionary<string, object?>
        {
            ["op"] = "set_freecam_pose",
            ["pos"] = pos,
            ["yaw"] = yaw,
            ["pitch"] = pitch,
        });
        _ = NativeMethods.CallJson(NativeMethods.eod_studio_live_json, _handle, json);
    }

    /// Synchronous read-only 3D overlay projection (<10 µs CPU) for 0-frame lockstep viewport rendering.
    public OverlayFrame BuildOverlayFrameNow(
        FreecamPose camera,
        ulong? selectedEntityId,
        int? hotHandle,
        float aspect)
    {
        if (_handle == IntPtr.Zero) return OverlayFrame.Empty;
        var req = new Dictionary<string, object?>
        {
            ["camera"] = new Dictionary<string, object?>
            {
                ["pos"] = camera.Pos,
                ["yaw"] = camera.Yaw,
                ["pitch"] = camera.Pitch,
                ["fov_deg"] = camera.FovDeg,
                ["move_speed"] = camera.MoveSpeed,
            },
            ["aspect"] = aspect,
        };
        if (selectedEntityId.HasValue) req["selected_entity_id"] = selectedEntityId.Value;
        if (hotHandle.HasValue) req["hot_handle"] = hotHandle.Value;
        string json = StudioJson.SerializeObject(req);
        string raw = NativeMethods.CallJson(NativeMethods.eod_studio_overlay_json, _handle, json);
        try
        {
            var env = StudioJson.Deserialize<FfiEnvelope<OverlayFrame>>(raw);
            return env.Ok && env.Data is not null ? env.Data : OverlayFrame.Empty;
        }
        catch
        {
            return OverlayFrame.Empty;
        }
    }

    public Task LiveSendDriveInputAsync(bool focused, IReadOnlyList<byte> vkKeys)
    {
        int[] keys = new int[vkKeys.Count];
        for (int i = 0; i < vkKeys.Count; i++) keys[i] = vkKeys[i];
        return CallLiveAsync<bool>(new()
        {
            ["op"] = "send_drive_input",
            ["focused"] = focused,
            ["vk_keys"] = keys,
        });
    }

    public Task<DeltaSyncReport> LiveFlushDeltasAsync() =>
        CallLiveAsync<DeltaSyncReport>(new() { ["op"] = "flush_deltas" });

    public Task<DeltaSyncReport> LiveResyncSceneAsync() =>
        CallLiveAsync<DeltaSyncReport>(new() { ["op"] = "resync_scene" });

    public async Task<OverlayFrame> BuildOverlayFrameAsync(
        FreecamPose camera,
        ulong? selectedEntityId,
        float aspect) =>
        await Task.Run(() => BuildOverlayFrameNow(camera, selectedEntityId, null, aspect)).ConfigureAwait(false);
}
