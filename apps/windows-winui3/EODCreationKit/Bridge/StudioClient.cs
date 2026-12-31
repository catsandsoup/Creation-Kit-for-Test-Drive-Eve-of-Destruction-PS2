namespace EODCreationKit.Bridge;

/// Thread-safe C# client isolating all Rust `eod-ffi` (`eod_ffi.dll`) calls off the UI thread.
public sealed partial class StudioClient : IDisposable
{
    private readonly SemaphoreSlim _actorGate = new(1, 1);
    private readonly SemaphoreSlim _pictureGate = new(2, 2);
    private IntPtr _handle;
    private int _disposed;

    internal IntPtr Handle => _handle;

    public StudioClient()
    {
        _handle = NativeMethods.eod_studio_new();
        if (_handle == IntPtr.Zero)
        {
            throw new InvalidOperationException("Failed to allocate Rust StudioHandle from eod_ffi.dll.");
        }
        AppDomain.CurrentDomain.ProcessExit += OnProcessExit;
    }

    private void OnProcessExit(object? sender, EventArgs e) => StopGameBeforeQuitting();

    public void StopGameBeforeQuitting()
    {
        IntPtr h = _handle;
        if (h == IntPtr.Zero) return;
        _ = NativeMethods.CallJson(NativeMethods.eod_studio_agent_json, h, "{\"do\":\"stop\"}");
        _ = NativeMethods.CallJson(NativeMethods.eod_studio_live_json, h, "{\"op\":\"stop\"}");
    }

    public void Dispose()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0) return;
        AppDomain.CurrentDomain.ProcessExit -= OnProcessExit;
        StopGameBeforeQuitting();
        IntPtr h = Interlocked.Exchange(ref _handle, IntPtr.Zero);
        if (h != IntPtr.Zero)
        {
            NativeMethods.eod_studio_free(h);
        }
        _actorGate.Dispose();
        _pictureGate.Dispose();
    }

    public async Task<RetailInstallStatus> DetectRetailAsync() =>
        (await CallQueryAsync<RetailStatusPayload>(new() { ["query"] = "detect_retail" }).ConfigureAwait(false)).Status;

    public async Task<CatalogSummary> CatalogSummaryAsync() =>
        (await CallQueryAsync<CatalogSummaryPayload>(new() { ["query"] = "catalog_summary" }).ConfigureAwait(false)).Summary;

    public async Task<List<RetailTrackTemplate>> ListTemplatesAsync() =>
        (await CallQueryAsync<TemplatesPayload>(new() { ["query"] = "list_templates" }).ConfigureAwait(false)).Templates;

    public async Task<AssetSearchResult> QueryAssetsAsync(
        AssetTab tab,
        string search,
        string? category,
        int limit = 240)
    {
        var q = new Dictionary<string, object?>
        {
            ["tab"] = tab.WireValue(),
            ["limit"] = limit,
        };
        if (!string.IsNullOrWhiteSpace(search))
        {
            q["search"] = search.Trim();
        }
        if (!string.IsNullOrEmpty(category))
        {
            q["category"] = category;
        }
        var payload = await CallQueryAsync<AssetsPayload>(new()
        {
            ["query"] = "query_assets",
            ["asset_query"] = q,
        }).ConfigureAwait(false);
        return payload.Result;
    }

    public async Task<(string ProjectsDir, List<ProjectCardSummary> Projects)> ListProjectsAsync()
    {
        var p = await CallQueryAsync<ProjectsPayload>(new() { ["query"] = "list_projects" }).ConfigureAwait(false);
        return (p.ProjectsDir, p.Projects);
    }

    public async Task<string?> AssetPictureAsync(AssetSearchItem item)
    {
        Dictionary<string, string> query;
        if (item.Tab == AssetTab.Objects)
        {
            query = new()
            {
                ["query"] = "object_thumbnail",
                ["archive_rel"] = item.ArchiveRel,
                ["key"] = item.Key,
            };
        }
        else if (!string.IsNullOrEmpty(item.ThumbArchiveRel) && !string.IsNullOrEmpty(item.ThumbMember))
        {
            query = new()
            {
                ["query"] = "texture_thumbnail",
                ["archive_rel"] = item.ThumbArchiveRel,
                ["member"] = item.ThumbMember,
            };
        }
        else
        {
            return null;
        }

        string json = StudioJson.SerializeObject(query);
        await _pictureGate.WaitAsync().ConfigureAwait(false);
        try
        {
            return await Task.Run(() =>
            {
                if (_handle == IntPtr.Zero) return null;
                string raw = NativeMethods.CallJson(NativeMethods.eod_studio_query_json, _handle, json);
                try
                {
                    var env = StudioJson.Deserialize<FfiEnvelope<ThumbnailPayload>>(raw);
                    return env.Ok ? env.Data?.PngPath : null;
                }
                catch
                {
                    return null;
                }
            }).ConfigureAwait(false);
        }
        finally
        {
            _pictureGate.Release();
        }
    }

    public Task<CommandOutcome> IndexRetailAssetsAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "index_retail_assets" });

    public Task<CommandOutcome> CreateProjectAsync(
        string parentDir,
        string projectName,
        string description,
        string author,
        string version,
        string firstTrackName,
        string gameMode,
        string weather,
        TrackOriginSpec origin) =>
        CallDispatchAsync(new()
        {
            ["cmd"] = "create_project",
            ["parent_dir"] = parentDir,
            ["project_name"] = projectName,
            ["description"] = description,
            ["author"] = author,
            ["version"] = version,
            ["first_track_name"] = firstTrackName,
            ["game_mode"] = gameMode,
            ["weather"] = weather,
            ["origin"] = origin.ToJsonObject(),
        });

    public Task<CommandOutcome> OpenProjectAsync(string bundleDir) =>
        CallDispatchAsync(new() { ["cmd"] = "open_project", ["bundle_dir"] = bundleDir });

    public Task<CommandOutcome> RemoveProjectToTrashAsync(string bundleDir) =>
        CallDispatchAsync(new() { ["cmd"] = "remove_project_to_trash", ["bundle_dir"] = bundleDir });

    public async Task<ActiveSceneSnapshot> ActiveSceneSnapshotAsync() =>
        (await CallQueryAsync<SceneSnapshotPayload>(new() { ["query"] = "active_scene_snapshot" }).ConfigureAwait(false)).Snapshot;

    public Task<CommandOutcome> SetTrackEditModeAsync(TrackEditMode mode) =>
        CallDispatchAsync(new() { ["cmd"] = "set_track_edit_mode", ["mode"] = mode.WireValue() });

    public Task<CommandOutcome> SpawnEntityAsync(
        string name,
        EntityKind kind,
        EntityLayer layer,
        string? assetKey,
        float[] transform)
    {
        var body = new Dictionary<string, object?>
        {
            ["cmd"] = "spawn_entity",
            ["name"] = name,
            ["kind"] = kind.WireValue(),
            ["layer"] = layer.WireValue(),
            ["transform"] = transform,
        };
        if (assetKey is not null) body["asset_key"] = assetKey;
        return CallDispatchAsync(body);
    }

    public Task<CommandOutcome> SetEntityTransformAsync(ulong entityId, float[] transform) =>
        CallDispatchAsync(new() { ["cmd"] = "set_entity_transform", ["entity_id"] = entityId, ["transform"] = transform });

    public Task<CommandOutcome> UpdateEntityMetaAsync(
        ulong entityId,
        string? name = null,
        bool? visible = null,
        bool? frozen = null,
        EntityLayer? layer = null)
    {
        var body = new Dictionary<string, object?> { ["cmd"] = "update_entity_meta", ["entity_id"] = entityId };
        if (name is not null) body["name"] = name;
        if (visible.HasValue) body["visible"] = visible.Value;
        if (frozen.HasValue) body["frozen"] = frozen.Value;
        if (layer.HasValue) body["layer"] = layer.Value.WireValue();
        return CallDispatchAsync(body);
    }

    public Task<CommandOutcome> DuplicateEntityAsync(ulong entityId) =>
        CallDispatchAsync(new() { ["cmd"] = "duplicate_entity", ["entity_id"] = entityId });

    public Task<CommandOutcome> CopyEntityAsync(ulong entityId) =>
        CallDispatchAsync(new() { ["cmd"] = "copy_entity", ["entity_id"] = entityId });

    public Task<CommandOutcome> CutEntityAsync(ulong entityId) =>
        CallDispatchAsync(new() { ["cmd"] = "cut_entity", ["entity_id"] = entityId });

    public Task<CommandOutcome> PasteEntityAsync(float[]? position)
    {
        var body = new Dictionary<string, object?> { ["cmd"] = "paste_entity" };
        if (position is not null) body["position"] = position;
        return CallDispatchAsync(body);
    }

    public Task<CommandOutcome> DeleteEntityAsync(ulong entityId) =>
        CallDispatchAsync(new() { ["cmd"] = "delete_entity", ["entity_id"] = entityId });

    public Task<CommandOutcome> CleanChaosAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "clean_chaos" });

    public Task<CommandOutcome> SaveCurrentModeAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "save_current_mode" });

    public Task<CommandOutcome> SaveAllAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "save_all" });

    public Task<CommandOutcome> UndoAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "undo" });

    public Task<CommandOutcome> RedoAsync() =>
        CallDispatchAsync(new() { ["cmd"] = "redo" });

    public Task<LiveSessionStatus> LiveConnectOrLaunchAsync() =>
        CallLiveAsync<LiveSessionStatus>(new() { ["op"] = "connect_or_launch" });

    public Task<LiveSessionStatus> LiveRelaunchAndResyncAsync() =>
        CallLiveAsync<LiveSessionStatus>(new() { ["op"] = "relaunch_and_resync" });

    public Task<LiveSessionStatus> LiveSetSimModeAsync(SimMode mode) =>
        CallLiveAsync<LiveSessionStatus>(new() { ["op"] = "set_sim_mode", ["mode"] = mode.WireValue() });

    public Task<LiveSessionStatus> LivePollStatusAsync() =>
        CallLiveAsync<LiveSessionStatus>(new() { ["op"] = "poll_status" });

    public Task<LiveSessionStatus> LiveLobbyAsync(Dictionary<string, object?> request) =>
        CallLiveAsync<LiveSessionStatus>(new() { ["op"] = "lobby", ["request"] = request });

    public Task<LiveSessionStatus> LiveStopAsync() =>
        CallLiveAsync<LiveSessionStatus>(new() { ["op"] = "stop" });

    public async Task<CommandOutcome> CallDispatchAsync(Dictionary<string, object?> body)
    {
        string json = StudioJson.SerializeObject(body);
        await _actorGate.WaitAsync().ConfigureAwait(false);
        try
        {
            return await Task.Run(() =>
            {
                string raw = NativeMethods.CallJson(NativeMethods.eod_studio_dispatch_json, _handle, json);
                return DecodeEnvelope<CommandOutcome>(raw);
            }).ConfigureAwait(false);
        }
        finally
        {
            _actorGate.Release();
        }
    }

    private async Task<T> CallQueryAsync<T>(Dictionary<string, object?> body)
    {
        string json = StudioJson.SerializeObject(body);
        await _actorGate.WaitAsync().ConfigureAwait(false);
        try
        {
            return await Task.Run(() =>
            {
                string raw = NativeMethods.CallJson(NativeMethods.eod_studio_query_json, _handle, json);
                return DecodeEnvelope<T>(raw);
            }).ConfigureAwait(false);
        }
        finally
        {
            _actorGate.Release();
        }
    }

    private async Task<T> CallLiveAsync<T>(Dictionary<string, object?> body)
    {
        string json = StudioJson.SerializeObject(body);
        await _actorGate.WaitAsync().ConfigureAwait(false);
        try
        {
            return await Task.Run(() =>
            {
                string raw = NativeMethods.CallJson(NativeMethods.eod_studio_live_json, _handle, json);
                return DecodeEnvelope<T>(raw);
            }).ConfigureAwait(false);
        }
        finally
        {
            _actorGate.Release();
        }
    }

    internal static T DecodeEnvelope<T>(string raw)
    {
        var env = StudioJson.Deserialize<FfiEnvelope<T>>(raw);
        if (env.Ok && env.Data is not null)
        {
            return env.Data;
        }
        throw new StudioClientException(env.Error ?? "Unknown Rust bridge error");
    }
}
