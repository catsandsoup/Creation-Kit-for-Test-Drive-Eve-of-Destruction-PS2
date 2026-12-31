using EODCreationKit.Bridge;

namespace EODCreationKit.State;

/// Runs Scene View pointer actions sequentially, coalescing intermediate cursor moves.
/// ledger: WF2-VIEW-01
public sealed class ViewportPointer
{
    public abstract record Step
    {
        public abstract string Tag { get; }
        public sealed record Hover(float U, float V) : Step { public override string Tag => "hover"; }
        public sealed record Leave : Step { public override string Tag => "leave"; }
        public sealed record Select(ulong? EntityId) : Step { public override string Tag => "select"; }
        public sealed record Press(float U, float V) : Step { public override string Tag => "press"; }
        public sealed record Click(float U, float V, bool Alt) : Step { public override string Tag => "click"; }
        public sealed record Use(Dictionary<string, object?> Tool) : Step { public override string Tag => "use"; }
        public sealed record DeletePoint : Step { public override string Tag => "deletePoint"; }
        public sealed record Drag(float U, float V, bool Ground, bool Align) : Step { public override string Tag => "drag"; }
        public sealed record EndDrag(bool Cancel) : Step { public override string Tag => "endDrag"; }
        public sealed record DropToGround(ulong EntityId, bool Align) : Step { public override string Tag => "dropToGround"; }
        public sealed record Preview(string Key, float U, float V) : Step { public override string Tag => "preview"; }
        public sealed record ClearPreview : Step { public override string Tag => "clearPreview"; }
        public sealed record Place(AssetSearchItem Item, float U, float V, bool Align) : Step { public override string Tag => "place"; }
        public sealed record LookAhead : Step { public override string Tag => "lookAhead"; }
    }

    private enum GripKind { Nothing, Object, Car, Brush, Point }

    private readonly StudioAppModel _model;
    private readonly List<Step> _waiting = [];
    private bool _running;
    private GripKind _grip = GripKind.Nothing;
    private ulong _heldObjectId;
    private CancellationTokenSource? _holdingCts;

    public CanvasLink Link { get; }

    public ViewportPointer(StudioAppModel model)
    {
        _model = model;
        Link = new CanvasLink(model.Client);
    }

    public void Send(Step step)
    {
        if (_model.LiveStatus?.Connected != true)
        {
            _waiting.Clear();
            return;
        }
        if (_waiting.Count > 0 && Merge(_waiting[^1], step) is Step merged)
        {
            _waiting[^1] = merged;
        }
        else
        {
            _waiting.Add(step);
        }
        if (_running) return;
        _running = true;
        _ = DrainAsync();
    }

    private async Task DrainAsync()
    {
        try
        {
            while (_waiting.Count > 0)
            {
                Step next = _waiting[0];
                _waiting.RemoveAt(0);
                try
                {
                    await PerformAsync(next);
                }
                catch (Exception ex)
                {
                    Report(ex, next);
                }
            }
        }
        finally
        {
            _running = false;
        }
    }

    private static Step? Merge(Step oldStep, Step newStep) => (oldStep, newStep) switch
    {
        (Step.Hover, Step.Hover or Step.Leave) => newStep,
        (Step.Leave, Step.Leave) => newStep,
        (Step.Select, Step.Select) => newStep,
        (Step.Preview, Step.Preview or Step.ClearPreview or Step.Place) => newStep,
        (Step.Drag, Step.Drag) => newStep,
        (Step.LookAhead, Step.LookAhead) => newStep,
        (Step.Use, Step.Use) => newStep,
        _ => null,
    };

    private async Task PerformAsync(Step step)
    {
        switch (step)
        {
            case Step.Hover h:
            {
                var reply = await Link.RunAsync("hover", new() { ["u"] = h.U, ["v"] = h.V });
                _model.HoveredName = reply.Target?.Name;
                if (_model.HotHandle != reply.Handle) _model.HotHandle = reply.Handle;
                break;
            }
            case Step.Leave:
                _model.HoveredName = null;
                _model.HotHandle = null;
                _ = await Link.RunAsync("leave");
                break;
            case Step.Select s:
                _ = await Link.RunAsync("select", s.EntityId.HasValue ? new() { ["entity_id"] = s.EntityId.Value } : null);
                break;
            case Step.Press p:
            {
                _grip = GripKind.Nothing;
                var reply = await Link.RunAsync("press", new() { ["u"] = p.U, ["v"] = p.V });
                if (reply.ToolHeld)
                {
                    _grip = reply.Path is null ? GripKind.Brush : GripKind.Point;
                    if (reply.Path is not null) _model.Tools.Point = reply.Point;
                    else KeepHolding(p.U, p.V);
                    _model.NoteReport(reply.Sync);
                }
                else if (reply.GrabId.HasValue)
                {
                    _grip = GripKind.Object;
                    _heldObjectId = reply.GrabId.Value;
                }
                else if (reply.CarSlot.HasValue)
                {
                    _grip = GripKind.Car;
                    _model.ShowStatusToast($"Holding car {reply.CarSlot.Value}. Let go while moving to throw it.");
                    KeepHolding(p.U, p.V);
                }
                break;
            }
            case Step.Click c:
            {
                if (_grip == GripKind.Car)
                {
                    await LetGoAsync(cancel: true);
                    return;
                }
                if (!c.Alt && _grip != GripKind.Nothing && _grip != GripKind.Object)
                {
                    await LetGoAsync(cancel: false);
                    return;
                }
                bool usesTool = _model.ActiveScene is { } sc &&
                                !string.Equals(_model.Tools.Body(sc.Mode).GetValueOrDefault("tool") as string, "none", StringComparison.Ordinal);
                var reply = await Link.RunAsync("click", new() { ["u"] = c.U, ["v"] = c.V, ["alt"] = c.Alt });
                if (usesTool)
                {
                    _model.NoteReport(reply.Sync);
                    bool missed = _model.Adopt(reply, clicked: true);
                    await _model.RefreshActiveSceneAsync();
                    if (!missed) return;
                    _ = await Link.RunAsync("use", new() { ["tool"] = new Dictionary<string, object?> { ["tool"] = "none" } });
                    reply = await Link.RunAsync("click", new() { ["u"] = c.U, ["v"] = c.V });
                }
                if (_model.ActiveScene?.Viewport.Tool == ViewportTool.Ruler)
                {
                    await _model.RefreshActiveSceneAsync();
                }
                else
                {
                    _model.SelectedEntityId = reply.Target?.EntityId;
                }
                break;
            }
            case Step.Use u:
                _ = await Link.RunAsync("use", new() { ["tool"] = u.Tool });
                break;
            case Step.DeletePoint:
            {
                var reply = await Link.RunAsync("delete_point");
                _model.Tools.Point = null;
                _model.NoteReport(reply.Sync);
                await _model.RefreshActiveSceneAsync();
                break;
            }
            case Step.Drag d:
                await DragAsync(d.U, d.V, d.Ground, d.Align);
                break;
            case Step.EndDrag e:
                await LetGoAsync(e.Cancel);
                break;
            case Step.DropToGround dg:
            {
                var reply = await Link.RunAsync("drop_to_ground", new() { ["entity_id"] = dg.EntityId, ["align"] = dg.Align });
                _model.NoteReport(reply.Sync);
                await _model.RefreshActiveSceneAsync();
                break;
            }
            case Step.Preview pr:
                _ = await Link.RunAsync("preview", new() { ["asset_key"] = pr.Key, ["u"] = pr.U, ["v"] = pr.V });
                break;
            case Step.ClearPreview:
                _ = await Link.RunAsync("clear_preview");
                break;
            case Step.LookAhead:
                _model.LookedAt = (await Link.RunAsync("place_at", new() { ["u"] = 0.5f, ["v"] = 0.5f })).Pos;
                break;
            case Step.Place pl:
            {
                var reply = await Link.RunAsync("place_at", new() { ["u"] = pl.U, ["v"] = pl.V, ["asset_key"] = pl.Item.Key });
                await _model.SpawnRetailAssetAsync(pl.Item, reply.Pos);
                if (pl.Align && _model.SelectedEntityId.HasValue)
                {
                    Send(new Step.DropToGround(_model.SelectedEntityId.Value, Align: true));
                }
                break;
            }
        }
    }

    private async Task DragAsync(float u, float v, bool ground, bool align)
    {
        switch (_grip)
        {
            case GripKind.Object:
            {
                var reply = await Link.RunAsync("drag", new()
                {
                    ["entity_id"] = _heldObjectId,
                    ["u"] = u,
                    ["v"] = v,
                    ["on_ground"] = ground,
                    ["align"] = align,
                });
                _model.NoteReport(reply.Sync);
                _model.DragTick++;
                break;
            }
            case GripKind.Brush:
            case GripKind.Point:
            {
                if (_grip == GripKind.Brush) KeepHolding(u, v);
                var reply = await Link.RunAsync("tool_drag", new() { ["u"] = u, ["v"] = v });
                _model.NoteReport(reply.Sync);
                break;
            }
            case GripKind.Car:
            {
                KeepHolding(u, v);
                var reply = await Link.RunAsync("drag_car", new() { ["u"] = u, ["v"] = v });
                if (!reply.CarSlot.HasValue) _grip = GripKind.Nothing;
                break;
            }
        }
    }

    private void KeepHolding(float u, float v)
    {
        _holdingCts?.Cancel();
        var cts = new CancellationTokenSource();
        _holdingCts = cts;
        bool isBrush = _grip == GripKind.Brush;
        _ = Task.Run(async () =>
        {
            while (!cts.Token.IsCancellationRequested)
            {
                try
                {
                    await Task.Delay(isBrush ? 40 : 400, cts.Token);
                }
                catch (OperationCanceledException)
                {
                    return;
                }
                if (_grip == GripKind.Nothing) return;
                try
                {
                    _ = await Link.RunAsync(isBrush ? "tool_drag" : "drag_car", new() { ["u"] = u, ["v"] = v });
                }
                catch
                {
                    return;
                }
            }
        });
    }

    private async Task LetGoAsync(bool cancel)
    {
        _holdingCts?.Cancel();
        var wasGrip = _grip;
        _grip = GripKind.Nothing;
        switch (wasGrip)
        {
            case GripKind.Object:
            {
                var reply = await Link.RunAsync("end_drag", new() { ["cancel"] = cancel });
                _model.NoteReport(reply.Sync);
                await _model.RefreshActiveSceneAsync();
                break;
            }
            case GripKind.Car:
                _ = await Link.RunAsync("end_drag", new() { ["cancel"] = cancel });
                break;
            case GripKind.Brush:
            case GripKind.Point:
            {
                var reply = await Link.RunAsync("end_drag", new() { ["cancel"] = cancel });
                _model.NoteReport(reply.Sync);
                _ = _model.Adopt(reply, clicked: false);
                await _model.RefreshActiveSceneAsync();
                break;
            }
        }
    }

    private void Report(Exception ex, Step step)
    {
        if (step is Step.Hover or Step.Leave or Step.Select or Step.Use or Step.Preview or Step.ClearPreview or Step.LookAhead)
        {
            return;
        }
        if (step is Step.Drag) _grip = GripKind.Nothing;
        _model.ErrorBanner = ex.Message;
    }
}
