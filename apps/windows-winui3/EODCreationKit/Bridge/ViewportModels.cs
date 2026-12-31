using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

public enum ViewportTool
{
    Select,
    Move,
    Rotate,
    Scale,
    Skew,
    Ruler,
}

public static class ViewportToolExtensions
{
    public static string WireValue(this ViewportTool tool) => tool switch
    {
        ViewportTool.Select => "select",
        ViewportTool.Move => "move",
        ViewportTool.Rotate => "rotate",
        ViewportTool.Scale => "scale",
        ViewportTool.Skew => "skew",
        ViewportTool.Ruler => "ruler",
        _ => "select",
    };

    public static string Title(this ViewportTool tool) => tool switch
    {
        ViewportTool.Select => "Select",
        ViewportTool.Move => "Move",
        ViewportTool.Rotate => "Rotate",
        ViewportTool.Scale => "Scale",
        ViewportTool.Skew => "Skew",
        ViewportTool.Ruler => "Ruler",
        _ => "Select",
    };

    public static string ShortcutHint(this ViewportTool tool) => tool switch
    {
        ViewportTool.Select => "Q",
        ViewportTool.Move => "W",
        ViewportTool.Rotate => "E",
        ViewportTool.Scale => "R",
        ViewportTool.Skew => "Shift+R",
        ViewportTool.Ruler => "M",
        _ => "Q",
    };

    public static string FluentGlyph(this ViewportTool tool) => tool switch
    {
        ViewportTool.Select => "\uE8B0",
        ViewportTool.Move => "\uE759",
        ViewportTool.Rotate => "\uE7AD",
        ViewportTool.Scale => "\uE740",
        ViewportTool.Skew => "\uE8A9",
        ViewportTool.Ruler => "\uECC6",
        _ => "\uE8B0",
    };
}

public enum GizmoSpace
{
    World,
    Local,
}

public static class GizmoSpaceExtensions
{
    public static string WireValue(this GizmoSpace space) => space == GizmoSpace.Local ? "local" : "world";
    public static string Title(this GizmoSpace space) => space == GizmoSpace.Local ? "Local" : "World";
    public static string FluentGlyph(this GizmoSpace space) => space == GizmoSpace.Local ? "\uF158" : "\uE774";
}

public enum SelectionDisplayMode
{
    Full,
    None,
}

public static class SelectionDisplayModeExtensions
{
    public static string WireValue(this SelectionDisplayMode mode) =>
        mode == SelectionDisplayMode.None ? "none" : "full";
}

public enum ViewportProjection
{
    Perspective,
    Orthographic,
}

public static class ViewportProjectionExtensions
{
    public static string WireValue(this ViewportProjection p) =>
        p == ViewportProjection.Orthographic ? "orthographic" : "perspective";
    public static string Title(this ViewportProjection p) =>
        p == ViewportProjection.Orthographic ? "Orthographic" : "Perspective";
}

public sealed record SnappingSettings
{
    [JsonPropertyName("enabled")]
    public bool Enabled { get; init; }

    [JsonPropertyName("move_step")]
    public float[] MoveStep { get; init; } = [1f, 1f, 1f];

    [JsonPropertyName("rotate_deg")]
    public float RotateDeg { get; init; } = 15f;

    [JsonPropertyName("scale_step")]
    public float[] ScaleStep { get; init; } = [1f, 1f, 1f];

    [JsonPropertyName("forge_snap")]
    public bool ForgeSnap { get; init; } = true;

    [JsonPropertyName("forge_snap_radius_m")]
    public float ForgeSnapRadiusM { get; init; } = 1.5f;
}

public sealed record RulerState
{
    [JsonPropertyName("points")]
    public List<float[]> Points { get; init; } = [];
}

public sealed record ViewportToolState
{
    [JsonPropertyName("tool")]
    public ViewportTool Tool { get; init; } = ViewportTool.Select;

    [JsonPropertyName("gizmo_space")]
    public GizmoSpace GizmoSpace { get; init; } = GizmoSpace.World;

    [JsonPropertyName("snapping")]
    public SnappingSettings Snapping { get; init; } = new();

    [JsonPropertyName("selection_display")]
    public SelectionDisplayMode SelectionDisplay { get; init; } = SelectionDisplayMode.Full;

    [JsonPropertyName("projection")]
    public ViewportProjection Projection { get; init; } = ViewportProjection.Perspective;

    [JsonPropertyName("ruler")]
    public RulerState Ruler { get; init; } = new();
}

public struct FreecamPose : IEquatable<FreecamPose>
{
    [JsonPropertyName("pos")]
    public float[] Pos { get; set; } = [0f, 12f, -24f];

    [JsonPropertyName("yaw")]
    public float Yaw { get; set; } = 0f;

    [JsonPropertyName("pitch")]
    public float Pitch { get; set; } = -0.25f;

    [JsonPropertyName("fov_deg")]
    public float FovDeg { get; set; } = 60f;

    [JsonPropertyName("move_speed")]
    public float MoveSpeed { get; set; } = 24f;

    public FreecamPose() { }

    public FreecamPose(float[] pos, float yaw = 0f, float pitch = -0.25f, float fovDeg = 60f, float moveSpeed = 24f)
    {
        Pos = [pos[0], pos[1], pos[2]];
        Yaw = yaw;
        Pitch = pitch;
        FovDeg = fovDeg;
        MoveSpeed = moveSpeed;
    }

    public readonly FreecamPose Clone() => new([Pos[0], Pos[1], Pos[2]], Yaw, Pitch, FovDeg, MoveSpeed);

    public readonly ((float X, float Y, float Z) Right, (float X, float Y, float Z) Up, (float X, float Y, float Z) Fwd) Basis()
    {
        (float sy, float cy) = MathF.SinCos(Yaw);
        float clamped = Math.Clamp(Pitch, -1.45f, 1.45f);
        (float sp, float cp) = MathF.SinCos(clamped);
        return (
            Right: (cy, 0f, -sy),
            Up: (-sy * sp, cp, -cy * sp),
            Fwd: (sy * cp, sp, cy * cp)
        );
    }

    public void ApplyFly(float forward, float right, float up, float dt, bool boost)
    {
        if (dt <= 0f) return;
        var (r, _, f) = Basis();
        float speed = MoveSpeed * (boost ? 3f : 1f) * dt;
        Pos =
        [
            Pos[0] + (f.X * forward + r.X * right) * speed,
            Pos[1] + (f.Y * forward + up) * speed,
            Pos[2] + (f.Z * forward + r.Z * right) * speed,
        ];
    }

    public void ApplyLook(float dyaw, float dpitch)
    {
        Yaw += dyaw;
        Pitch = Math.Clamp(Pitch + dpitch, -1.45f, 1.45f);
    }

    public void ApplyOrbit(IReadOnlyList<float> pivot, float dyaw, float dpitch)
    {
        var arm = (X: Pos[0] - pivot[0], Y: Pos[1] - pivot[1], Z: Pos[2] - pivot[2]);
        static float Along((float X, float Y, float Z) a, (float X, float Y, float Z) b) =>
            a.X * b.X + a.Y * b.Y + a.Z * b.Z;

        var old = Basis();
        float x = Along(arm, old.Right);
        float y = Along(arm, old.Up);
        float z = Along(arm, old.Fwd);
        ApplyLook(dyaw, dpitch);
        var (r, u, f) = Basis();
        Pos =
        [
            pivot[0] + r.X * x + u.X * y + f.X * z,
            pivot[1] + r.Y * x + u.Y * y + f.Y * z,
            pivot[2] + r.Z * x + u.Z * y + f.Z * z,
        ];
    }

    public void ApplyPan(float dx, float dy)
    {
        var (r, u, _) = Basis();
        Pos =
        [
            Pos[0] + r.X * dx + u.X * dy,
            Pos[1] + r.Y * dx + u.Y * dy,
            Pos[2] + r.Z * dx + u.Z * dy,
        ];
    }

    public void ApplyDolly(float delta)
    {
        var (_, _, f) = Basis();
        Pos = [Pos[0] + f.X * delta, Pos[1] + f.Y * delta, Pos[2] + f.Z * delta];
    }

    public readonly float[] RaycastCursorPlacement(float u, float v, float aspect, float groundY = 0f)
    {
        float ndcX = u * 2f - 1f;
        float ndcY = 1f - v * 2f;
        float tanHalf = MathF.Tan(FovDeg * MathF.PI / 360f);
        var (r, up, f) = Basis();
        float rawX = f.X + r.X * (ndcX * tanHalf * aspect) + up.X * (ndcY * tanHalf);
        float rawY = f.Y + r.Y * (ndcX * tanHalf * aspect) + up.Y * (ndcY * tanHalf);
        float rawZ = f.Z + r.Z * (ndcX * tanHalf * aspect) + up.Z * (ndcY * tanHalf);
        float len = MathF.Max(1e-5f, MathF.Sqrt(rawX * rawX + rawY * rawY + rawZ * rawZ));
        float dx = rawX / len, dy = rawY / len, dz = rawZ / len;
        if (MathF.Abs(dy) > 1e-4f)
        {
            float t = (groundY - Pos[1]) / dy;
            if (t > 0.5f && t <= 180f)
            {
                return [Pos[0] + dx * t, groundY, Pos[2] + dz * t];
            }
        }
        return [Pos[0] + dx * 20f, Pos[1] + dy * 20f, Pos[2] + dz * 20f];
    }

    public readonly bool Equals(FreecamPose other) =>
        Pos.Length == 3 && other.Pos.Length == 3 &&
        Pos[0] == other.Pos[0] && Pos[1] == other.Pos[1] && Pos[2] == other.Pos[2] &&
        Yaw == other.Yaw && Pitch == other.Pitch && FovDeg == other.FovDeg && MoveSpeed == other.MoveSpeed;

    public override readonly bool Equals(object? obj) => obj is FreecamPose other && Equals(other);
    public override readonly int GetHashCode() => HashCode.Combine(Pos[0], Pos[1], Pos[2], Yaw, Pitch);
    public static bool operator ==(FreecamPose left, FreecamPose right) => left.Equals(right);
    public static bool operator !=(FreecamPose left, FreecamPose right) => !left.Equals(right);
}

public sealed record OverlayLine(
    [property: JsonPropertyName("x0")] float X0,
    [property: JsonPropertyName("y0")] float Y0,
    [property: JsonPropertyName("x1")] float X1,
    [property: JsonPropertyName("y1")] float Y1,
    [property: JsonPropertyName("color")] float[] Color
);

public sealed record OverlayLabel(
    [property: JsonPropertyName("u")] float U,
    [property: JsonPropertyName("v")] float V,
    [property: JsonPropertyName("text")] string Text,
    [property: JsonPropertyName("color")] float[] Color
);

public sealed record OverlayFrame(
    [property: JsonPropertyName("lines")] List<OverlayLine> Lines,
    [property: JsonPropertyName("labels")] List<OverlayLabel> Labels,
    [property: JsonPropertyName("gizmo_disabled")] bool GizmoDisabled,
    [property: JsonPropertyName("forge_snap_target_id")] ulong? ForgeSnapTargetId
)
{
    public static readonly OverlayFrame Empty = new([], [], false, null);
}
