using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

public enum SimMode
{
    EditLive,
    EditPaused,
    Drive,
}

public static class SimModeExtensions
{
    public static string WireValue(this SimMode mode) => mode switch
    {
        SimMode.EditLive => "edit_live",
        SimMode.EditPaused => "edit_paused",
        SimMode.Drive => "drive",
        _ => "edit_paused",
    };

    public static string Title(this SimMode mode) => mode switch
    {
        SimMode.EditLive => "Scene View (Running)",
        SimMode.EditPaused => "Scene View (Paused)",
        SimMode.Drive => "Game View",
        _ => "Scene View (Paused)",
    };
}

public sealed record ViewportSurfaceDescriptor(
    [property: JsonPropertyName("backend")] string Backend,
    [property: JsonPropertyName("iosurface_id")] uint? IoSurfaceId,
    [property: JsonPropertyName("frame_stream_path")] string? FrameStreamPath,
    [property: JsonPropertyName("width")] uint Width,
    [property: JsonPropertyName("height")] uint Height
);

public sealed record LiveCarState(
    [property: JsonPropertyName("slot")] uint Slot,
    [property: JsonPropertyName("pos")] float[] Pos,
    [property: JsonPropertyName("vel")] float[] Vel,
    [property: JsonPropertyName("damage")] float Damage,
    [property: JsonPropertyName("wrecked")] bool Wrecked,
    [property: JsonPropertyName("human")] bool Human
);

public sealed record DeltaSyncReport(
    [property: JsonPropertyName("applied_count")] int AppliedCount,
    [property: JsonPropertyName("failed_count")] int FailedCount,
    [property: JsonPropertyName("elapsed_ms")] float ElapsedMs,
    [property: JsonPropertyName("problems")] List<string> Problems,
    [property: JsonPropertyName("track_loading")] bool TrackLoading
);

public sealed record LiveSessionStatus(
    [property: JsonPropertyName("connected")] bool Connected,
    [property: JsonPropertyName("process_running")] bool ProcessRunning,
    [property: JsonPropertyName("crashed")] bool Crashed,
    [property: JsonPropertyName("exit_code")] int? ExitCode,
    [property: JsonPropertyName("sim_mode")] SimMode SimMode,
    [property: JsonPropertyName("port")] ushort Port,
    [property: JsonPropertyName("eod_binary")] string? EodBinary,
    [property: JsonPropertyName("surface")] ViewportSurfaceDescriptor Surface,
    [property: JsonPropertyName("fps")] float Fps,
    [property: JsonPropertyName("frame_time_ms")] float FrameTimeMs,
    [property: JsonPropertyName("renderer_backend")] string RendererBackend,
    [property: JsonPropertyName("map_name")] string MapName,
    [property: JsonPropertyName("camera_pos")] float[]? CameraPos,
    [property: JsonPropertyName("stderr_tail")] List<string> StderrTail,
    [property: JsonPropertyName("last_error")] string? LastError,
    [property: JsonPropertyName("lobby")] LobbyStatus? Lobby
);
