using EODCreationKit.Bridge;

namespace EODCreationKit.State;

public sealed partial class StudioAppModel
{
    public string ToolKey =>
        ActiveScene is { } sc ? StudioJson.SerializeObject(Tools.Body(sc.Mode)) : string.Empty;

    public void ApplyTool()
    {
        if (ActiveScene is not { } sc) return;
        Pointer.Send(new ViewportPointer.Step.Use(Tools.Body(sc.Mode)));
    }

    public PathInfo? ChosenPath =>
        Tools.Path is { } p ? ActiveScene?.Paths.FirstOrDefault(i => i.Path == p) : null;

    public List<PathInfo> Paths(params PathKind[] kinds) =>
        ActiveScene?.Paths.Where(p => kinds.Contains(p.Path.Kind)).ToList() ?? [];

    public async Task EditAsync(Dictionary<string, object?> body)
    {
        try
        {
            var outcome = await Client.CallDispatchAsync(body);
            await RefreshActiveSceneAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public void StartLine(EditTools.NewLineKind kind)
    {
        if (LiveStatus?.Connected != true)
        {
            ErrorBanner = "Start the game first. Lines are drawn on the running track.";
            return;
        }
        Tools.ForgetLine();
        if (kind == EditTools.NewLineKind.Spline) SelectedEntityId = null;
        Tools.Starting = kind;
        InspectorPresented = true;
        FocusViewportRequested();
    }

    public void ChoosePath(PathRef? path)
    {
        Tools.ForgetLine();
        if (path is not null) SelectedEntityId = null;
        Tools.Path = path;
        OnPropertyChanged(nameof(ChosenPath));
        FocusViewportRequested();
    }

    public void FinishDrawing()
    {
        Tools.Starting = null;
        Tools.Drawing = false;
        Tools.RacePart = null;
    }

    public Task EditPathAsync(PathRef path, Dictionary<string, object?> change) =>
        EditAsync(new() { ["cmd"] = "edit_path", ["path"] = path.ToBody(), ["change"] = change });

    public Task DeletePathAsync(PathRef path) =>
        EditAsync(new() { ["cmd"] = "delete_path", ["path"] = path.ToBody() });

    public async Task<bool> DeleteFromLineAsync()
    {
        if (Tools.RacePart.HasValue || Tools.Path is not { } path) return false;
        if (Tools.Point.HasValue)
        {
            Pointer.Send(new ViewportPointer.Step.DeletePoint());
        }
        else
        {
            await DeletePathAsync(path);
        }
        return true;
    }

    public bool EscapeLine()
    {
        if (Tools.IsDrawing || Tools.RacePart.HasValue)
        {
            FinishDrawing();
            return true;
        }
        if (Tools.Path is not null)
        {
            Tools.ForgetLine();
            OnPropertyChanged(nameof(ChosenPath));
            return true;
        }
        return false;
    }

    public async Task SetMaterialAsync(AssetSearchItem item)
    {
        if (!item.Key.StartsWith("tex/", StringComparison.Ordinal))
        {
            ErrorBanner = $"{item.Name} is not a picture. Choose one from Textures or Decals.";
            return;
        }
        if (ChosenPath is not { } info)
        {
            Tools.LineMaterial = item.Key;
            ShowStatusToast($"New markings use {item.Name}");
            return;
        }
        if (info.Path.Kind == PathKind.Decal)
        {
            await EditAsync(new()
            {
                ["cmd"] = "update_terrain_decal",
                ["decal_id"] = info.Path.Id ?? 0UL,
                ["material_key"] = item.Key,
            });
        }
        else if (info.Path.Kind == PathKind.Spline)
        {
            await SetRoadAsync(info, road: true, material: item.Key);
        }
    }

    public Task SetRoadAsync(PathInfo info, bool? road = null, RoadShape? shape = null, string? material = null)
    {
        var body = new Dictionary<string, object?>
        {
            ["cmd"] = "set_spline_road",
            ["spline_id"] = info.Path.Id ?? 0UL,
            ["road"] = road ?? info.Road,
            ["conformation"] = (shape ?? info.Conformation ?? RoadShape.CutAndFill).WireValue(),
        };
        if ((material ?? info.MaterialKey) is { } key) body["material_key"] = key;
        return EditAsync(body);
    }

    public async Task RunOnGroundAsync(string op, Dictionary<string, object?> fields)
    {
        if (LiveStatus?.Connected != true)
        {
            ErrorBanner = "Start the game first. This needs the ground of the running track.";
            return;
        }
        try
        {
            var reply = await Pointer.Link.RunAsync(op, fields);
            NoteReport(reply.Sync);
            await RefreshActiveSceneAsync();
            if (reply.Message is not null) ShowStatusToast(reply.Message);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task CheckTrackAsync()
    {
        try
        {
            Tools.Issues = (await Pointer.Link.RunAsync("check_track")).Issues;
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public void JumpTo(IReadOnlyList<float> spot)
    {
        if (spot.Count < 3) return;
        const float back = 22f;
        var next = FreecamPose;
        next.Pitch = -0.6f;
        next.Pos =
        [
            spot[0] - MathF.Sin(next.Yaw) * back,
            spot[1] + back * 0.7f,
            spot[2] - MathF.Cos(next.Yaw) * back,
        ];
        CameraSyncToken++;
        StreamFreecamPose(next);
    }

    public bool Adopt(CanvasReply reply, bool clicked)
    {
        if (ActiveScene is not { } sc || Tools.RacePart.HasValue ||
            sc.Mode is TrackEditMode.TerrainPaint or TrackEditMode.FoliagePaint)
        {
            return false;
        }
        if (reply.Path is not null) Tools.Starting = null;
        Tools.Path = reply.Path ?? (Tools.Starting is null ? null : Tools.Path);
        Tools.Point = reply.Point;
        Tools.Drawing = reply.Drawing && Tools.Starting is null;
        OnPropertyChanged(nameof(ChosenPath));
        return clicked && sc.Mode == TrackEditMode.SceneEdit && Tools.Path is null && !Tools.IsDrawing;
    }
}
