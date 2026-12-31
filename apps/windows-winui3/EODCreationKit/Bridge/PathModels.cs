using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

public enum PathKind
{
    Decal,
    Spline,
    MainRoute,
    AltRoute,
}

public static class PathKindExtensions
{
    public static string WireValue(this PathKind kind) => kind switch
    {
        PathKind.Decal => "decal",
        PathKind.Spline => "spline",
        PathKind.MainRoute => "main_route",
        PathKind.AltRoute => "alt_route",
        _ => "spline",
    };
}

public sealed record PathRef(
    [property: JsonPropertyName("kind")] PathKind Kind,
    [property: JsonPropertyName("id")] ulong? Id = null,
    [property: JsonPropertyName("index")] int? Index = null
)
{
    [JsonIgnore]
    public bool IsRoute => Kind is PathKind.MainRoute or PathKind.AltRoute;

    public Dictionary<string, object?> ToBody()
    {
        var body = new Dictionary<string, object?> { ["kind"] = Kind.WireValue() };
        if (Id.HasValue) body["id"] = Id.Value;
        if (Index.HasValue) body["index"] = Index.Value;
        return body;
    }
}

public enum RoadShape
{
    CutAndFill,
    Embankment,
    Bridge,
    Tunnel,
}

public static class RoadShapeExtensions
{
    public static string WireValue(this RoadShape shape) => shape switch
    {
        RoadShape.CutAndFill => "cut_and_fill",
        RoadShape.Embankment => "embankment",
        RoadShape.Bridge => "bridge",
        RoadShape.Tunnel => "tunnel",
        _ => "cut_and_fill",
    };

    public static string Title(this RoadShape shape) => shape switch
    {
        RoadShape.CutAndFill => "Cut and Fill",
        RoadShape.Embankment => "Embankment",
        RoadShape.Bridge => "Bridge",
        RoadShape.Tunnel => "Tunnel",
        _ => "Cut and Fill",
    };
}

public sealed record PathInfo(
    [property: JsonPropertyName("path")] PathRef Path,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("points")] int Points,
    [property: JsonPropertyName("closed")] bool Closed,
    [property: JsonPropertyName("length_m")] float LengthM,
    [property: JsonPropertyName("width_m")] float WidthM,
    [property: JsonPropertyName("outer_m")] float? OuterM,
    [property: JsonPropertyName("material_key")] string? MaterialKey,
    [property: JsonPropertyName("road")] bool Road,
    [property: JsonPropertyName("conformation")] RoadShape? Conformation,
    [property: JsonPropertyName("priority")] int Priority,
    [property: JsonPropertyName("visible")] bool Visible
)
{
    public string SummaryText => $"{Points} pts · {LengthM:F0} m";
}

public sealed record NavObstacle(
    [property: JsonPropertyName("id")] ulong Id,
    [property: JsonPropertyName("pos")] float[] Pos
);

public sealed record NavInfo(
    [property: JsonPropertyName("start_index")] int StartIndex,
    [property: JsonPropertyName("checkpoints")] List<int> Checkpoints,
    [property: JsonPropertyName("pit_point")] float[]? PitPoint,
    [property: JsonPropertyName("obstacles")] List<NavObstacle> Obstacles
);

public sealed record TrackIssue(
    [property: JsonPropertyName("severity")] string Severity,
    [property: JsonPropertyName("message")] string Message,
    [property: JsonPropertyName("location")] float[] Location
)
{
    public bool IsError => string.Equals(Severity, "error", StringComparison.OrdinalIgnoreCase);
}
