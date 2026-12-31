using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

public sealed record CanvasTarget(
    [property: JsonPropertyName("entity_id")] ulong? EntityId,
    [property: JsonPropertyName("name")] string? Name,
    [property: JsonPropertyName("pos")] float[] Pos,
    [property: JsonPropertyName("is_ground")] bool IsGround
);

public sealed record CanvasCamera(
    [property: JsonPropertyName("pos")] float[] Pos,
    [property: JsonPropertyName("yaw")] float Yaw,
    [property: JsonPropertyName("pitch")] float Pitch,
    [property: JsonPropertyName("fov_deg")] float FovDeg,
    [property: JsonPropertyName("aspect")] float Aspect
);

public sealed record CanvasReply(
    [property: JsonPropertyName("target")] CanvasTarget? Target,
    [property: JsonPropertyName("grab_id")] ulong? GrabId,
    [property: JsonPropertyName("car_slot")] uint? CarSlot,
    [property: JsonPropertyName("pos")] float[]? Pos,
    [property: JsonPropertyName("camera")] CanvasCamera? Camera,
    [property: JsonPropertyName("sync")] DeltaSyncReport? Sync,
    [property: JsonPropertyName("tool_held")] bool ToolHeld,
    [property: JsonPropertyName("path")] PathRef? Path,
    [property: JsonPropertyName("point")] int? Point,
    [property: JsonPropertyName("drawing")] bool Drawing,
    [property: JsonPropertyName("handle")] int? Handle,
    [property: JsonPropertyName("issues")] List<TrackIssue> Issues,
    [property: JsonPropertyName("message")] string? Message
);

/// Sends Scene View pointer operations to Rust on a dedicated background queue.
/// ledger: WF2-VIEW-01
public sealed class CanvasLink
{
    private readonly StudioClient _client;
    private readonly SemaphoreSlim _gate = new(1, 1);

    public CanvasLink(StudioClient client)
    {
        _client = client;
    }

    public async Task<CanvasReply> RunAsync(string op, Dictionary<string, object?>? fields = null)
    {
        var body = fields is not null
            ? new Dictionary<string, object?>(fields)
            : new Dictionary<string, object?>();
        body["op"] = op;
        string json = StudioJson.SerializeObject(body);

        await _gate.WaitAsync().ConfigureAwait(false);
        try
        {
            return await Task.Run(() => CallNative(json)).ConfigureAwait(false);
        }
        finally
        {
            _gate.Release();
        }
    }

    private CanvasReply CallNative(string json)
    {
        string raw = NativeMethods.CallJson(NativeMethods.eod_studio_canvas_json, _client.Handle, json);
        return StudioClient.DecodeEnvelope<CanvasReply>(raw);
    }
}
