using EODCreationKit.Bridge;

namespace EODCreationKit.State;

/// Edit menu, clipboard, library drag-and-drop ghost preview, and camera pivot framing.
/// ledger: WF2-EDIT-01
public sealed partial class StudioAppModel
{
    public enum EditAction
    {
        Cut,
        Copy,
        Paste,
        SelectAll,
        Undo,
        Redo,
        Duplicate,
    }

    private ulong? ObjectToEdit =>
        _activeScene is { Mode: TrackEditMode.SceneEdit or TrackEditMode.Navigation }
            ? _selectedEntityId
            : null;

    public async Task DeleteSelectedAsync()
    {
        if (await DeleteFromLineAsync()) return;
        if (ObjectToEdit is ulong id)
        {
            await DeleteEntityAsync(id);
        }
    }

    public async Task DuplicateSelectedAsync()
    {
        if (ObjectToEdit is ulong id)
        {
            await DuplicateEntityAsync(id);
        }
    }

    public async Task HideOrShowSelectedAsync()
    {
        if (ObjectToEdit is ulong id && SelectedEntity is { } entity)
        {
            await UpdateEntityMetaAsync(id, visible: !entity.Visible);
        }
    }

    public async Task CopySelectedAsync(bool cut)
    {
        if (ObjectToEdit is not ulong id) return;
        try
        {
            var outcome = cut
                ? await Client.CutEntityAsync(id)
                : await Client.CopyEntityAsync(id);
            if (cut) await RefreshActiveSceneAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task PasteAsync()
    {
        if (_activeScene is not { Mode: TrackEditMode.SceneEdit or TrackEditMode.Navigation }) return;
        try
        {
            float[]? spot = null;
            if (LiveStatus?.Connected == true && CursorOnPicture() is { } cursor)
            {
                spot = (await Pointer.Link.RunAsync("place_at", new() { ["u"] = cursor.U, ["v"] = cursor.V })).Pos;
            }
            var outcome = await Client.PasteEntityAsync(spot);
            await RefreshActiveSceneAsync();
            SelectedEntityId = ActiveScene?.Entities.LastOrDefault()?.Id;
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public Task PerformAsync(EditAction action) => action switch
    {
        EditAction.Cut => CopySelectedAsync(cut: true),
        EditAction.Copy => CopySelectedAsync(cut: false),
        EditAction.Paste => PasteAsync(),
        EditAction.Undo => ActiveScene?.CanUndo == true ? UndoAsync() : Task.CompletedTask,
        EditAction.Redo => ActiveScene?.CanRedo == true ? RedoAsync() : Task.CompletedTask,
        EditAction.Duplicate => DuplicateSelectedAsync(),
        _ => Task.CompletedTask,
    };

    public void DragFromLibrary(AssetSearchItem item)
    {
        if (_libraryDragCancelled || LiveStatus?.SimMode == SimMode.Drive) return;
        DraggedAsset ??= item;
        if (item.Tab != AssetTab.Objects) return;
        if (CursorOnPicture() is { } at)
        {
            Pointer.Send(new ViewportPointer.Step.Preview(item.Key, at.U, at.V));
        }
        else
        {
            Pointer.Send(new ViewportPointer.Step.ClearPreview());
        }
    }

    public void DropFromLibrary(bool alignToNormal = false)
    {
        _libraryDragCancelled = false;
        if (DraggedAsset is not { } item) return;
        DraggedAsset = null;
        if (CursorOnPicture() is not { } at)
        {
            Pointer.Send(new ViewportPointer.Step.ClearPreview());
            return;
        }
        if (item.Tab != AssetTab.Objects)
        {
            _ = SetMaterialAsync(item);
            return;
        }
        _ = PlaceAssetAsync(item, at.U, at.V, alignToNormal);
    }

    public bool CancelLibraryDrag()
    {
        if (DraggedAsset is null) return false;
        _libraryDragCancelled = true;
        DraggedAsset = null;
        Pointer.Send(new ViewportPointer.Step.ClearPreview());
        return true;
    }

    public float[] CameraPivot(FreecamPose pose)
    {
        var (_, _, f) = pose.Basis();
        (float Depth, float Off) Ahead(IReadOnlyList<float> p)
        {
            float dx = p[0] - pose.Pos[0];
            float dy = p[1] - pose.Pos[1];
            float dz = p[2] - pose.Pos[2];
            float depth = dx * f.X + dy * f.Y + dz * f.Z;
            float off = MathF.Sqrt(MathF.Max(0f, dx * dx + dy * dy + dz * dz - depth * depth));
            return (depth, off);
        }

        if (SelectedEntity?.Transform is { Length: >= 15 } m)
        {
            float[] at = [m[12], m[13], m[14]];
            var seen = Ahead(at);
            if (seen.Depth > 1f && seen.Off < seen.Depth) return at;
        }

        float lookDepth = LookedAt is { Length: >= 3 } pt ? Ahead(pt).Depth : 0f;
        float reach = lookDepth > 1f ? lookDepth : 20f;
        return [pose.Pos[0] + f.X * reach, pose.Pos[1] + f.Y * reach, pose.Pos[2] + f.Z * reach];
    }

    public async Task FocusSelectedEntityAsync()
    {
        if (SelectedEntity is not { } entity) return;
        try
        {
            var camera = (await Pointer.Link.RunAsync("frame", new() { ["entity_id"] = entity.Id })).Camera;
            if (camera is null) return;
            var next = FreecamPose;
            next.Pos = camera.Pos;
            next.Pitch = camera.Pitch;
            CameraSyncToken++;
            StreamFreecamPose(next);
            ShowStatusToast($"Focused {entity.Name}");
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }
}
