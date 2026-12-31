using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

public enum TrackEditMode
{
    SceneEdit,
    TerrainPaint,
    TerrainDecals,
    FoliagePaint,
    Navigation,
}

public static class TrackEditModeExtensions
{
    public static string WireValue(this TrackEditMode mode) => mode switch
    {
        TrackEditMode.SceneEdit => "scene_edit",
        TrackEditMode.TerrainPaint => "terrain_paint",
        TrackEditMode.TerrainDecals => "terrain_decals",
        TrackEditMode.FoliagePaint => "foliage_paint",
        TrackEditMode.Navigation => "navigation",
        _ => "scene_edit",
    };

    public static string Title(this TrackEditMode mode) => mode switch
    {
        TrackEditMode.SceneEdit => "Scene Edit",
        TrackEditMode.TerrainPaint => "Terrain Paint",
        TrackEditMode.TerrainDecals => "Terrain Decals",
        TrackEditMode.FoliagePaint => "Foliage Paint",
        TrackEditMode.Navigation => "Navigation",
        _ => "Scene Edit",
    };

    public static string FluentGlyph(this TrackEditMode mode) => mode switch
    {
        TrackEditMode.SceneEdit => "\uF158",
        TrackEditMode.TerrainPaint => "\uE790",
        TrackEditMode.TerrainDecals => "\uE8B9",
        TrackEditMode.FoliagePaint => "\uE9C0",
        TrackEditMode.Navigation => "\uE816",
        _ => "\uF158",
    };
}

public enum EntityKind
{
    AssetProp,
    InvisibleTrackBarrier,
    InvisibleHeightBarrier,
    Group,
}

public static class EntityKindExtensions
{
    public static string WireValue(this EntityKind kind) => kind switch
    {
        EntityKind.AssetProp => "asset_prop",
        EntityKind.InvisibleTrackBarrier => "invisible_track_barrier",
        EntityKind.InvisibleHeightBarrier => "invisible_height_barrier",
        EntityKind.Group => "group",
        _ => "asset_prop",
    };

    public static string Label(this EntityKind kind) => kind switch
    {
        EntityKind.AssetProp => "Prop",
        EntityKind.InvisibleTrackBarrier => "Track Barrier",
        EntityKind.InvisibleHeightBarrier => "Height Barrier",
        EntityKind.Group => "Group",
        _ => "Prop",
    };

    public static string FluentGlyph(this EntityKind kind) => kind switch
    {
        EntityKind.AssetProp => "\uF158",
        EntityKind.InvisibleTrackBarrier => "\uEA18",
        EntityKind.InvisibleHeightBarrier => "\uE74A",
        EntityKind.Group => "\uE8B7",
        _ => "\uF158",
    };
}

public enum EntityLayer
{
    Permanent,
    Chaos,
}

public static class EntityLayerExtensions
{
    public static string WireValue(this EntityLayer layer) =>
        layer == EntityLayer.Chaos ? "chaos" : "permanent";

    public static string Title(this EntityLayer layer) =>
        layer == EntityLayer.Chaos ? "Chaos" : "Permanent";
}

public sealed record SceneEntity(
    [property: JsonPropertyName("id")] ulong Id,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("kind")] EntityKind Kind,
    [property: JsonPropertyName("layer")] EntityLayer Layer,
    [property: JsonPropertyName("asset_key")] string? AssetKey,
    [property: JsonPropertyName("transform")] float[] Transform,
    [property: JsonPropertyName("visible")] bool Visible,
    [property: JsonPropertyName("frozen")] bool Frozen
)
{
    public bool IsChaos => Layer == EntityLayer.Chaos;
}

public sealed record TerrainLayerDef(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("surface")] string Surface,
    [property: JsonPropertyName("tiling")] float[] Tiling,
    [property: JsonPropertyName("visible")] bool Visible,
    [property: JsonPropertyName("texture_key")] string? TextureKey
);

public sealed record TerrainSummary(
    [property: JsonPropertyName("grid_n")] uint GridN,
    [property: JsonPropertyName("extent_m")] float ExtentM,
    [property: JsonPropertyName("min_height")] float MinHeight,
    [property: JsonPropertyName("max_height")] float MaxHeight,
    [property: JsonPropertyName("painted_cells")] int PaintedCells,
    [property: JsonPropertyName("hole_count")] int HoleCount,
    [property: JsonPropertyName("layers")] List<TerrainLayerDef> Layers
);

public sealed record ActiveSceneSnapshot(
    [property: JsonPropertyName("bundle_dir")] string BundleDir,
    [property: JsonPropertyName("project_name")] string ProjectName,
    [property: JsonPropertyName("active_track_id")] string ActiveTrackId,
    [property: JsonPropertyName("mode")] TrackEditMode Mode,
    [property: JsonPropertyName("dirty")] bool Dirty,
    [property: JsonPropertyName("dirty_modes")] List<TrackEditMode> DirtyModes,
    [property: JsonPropertyName("can_undo")] bool CanUndo,
    [property: JsonPropertyName("can_redo")] bool CanRedo,
    [property: JsonPropertyName("permanent_count")] int PermanentCount,
    [property: JsonPropertyName("chaos_count")] int ChaosCount,
    [property: JsonPropertyName("entities")] List<SceneEntity> Entities,
    [property: JsonPropertyName("viewport")] ViewportToolState Viewport,
    [property: JsonPropertyName("terrain")] TerrainSummary? Terrain,
    [property: JsonPropertyName("decal_count")] int? DecalCount,
    [property: JsonPropertyName("foliage_count")] int? FoliageCount,
    [property: JsonPropertyName("nav_point_count")] int? NavPointCount,
    [property: JsonPropertyName("nav_checkpoint_count")] int? NavCheckpointCount,
    [property: JsonPropertyName("nav_has_pit")] bool? NavHasPit,
    [property: JsonPropertyName("spline_count")] int? SplineCount,
    [property: JsonPropertyName("paths")] List<PathInfo> Paths,
    [property: JsonPropertyName("nav")] NavInfo Nav
);

internal sealed record SceneSnapshotPayload([property: JsonPropertyName("snapshot")] ActiveSceneSnapshot Snapshot);

/// Pure-C# column-major `mat4` affine compose/decompose matching `eod-formats::scene` and Swift `AffineTRS`.
public struct AffineTRS : IEquatable<AffineTRS>
{
    public float PosX { get; set; }
    public float PosY { get; set; }
    public float PosZ { get; set; }
    public float RotX { get; set; }
    public float RotY { get; set; }
    public float RotZ { get; set; }
    public float ScaleX { get; set; } = 1f;
    public float ScaleY { get; set; } = 1f;
    public float ScaleZ { get; set; } = 1f;
    public float SkewXY { get; set; }
    public float SkewXZ { get; set; }
    public float SkewYZ { get; set; }

    public AffineTRS() { }

    public static float[] IdentityMat4() =>
        [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

    public readonly float[] ToMat4()
    {
        float rx = RotX * MathF.PI / 180f;
        float ry = RotY * MathF.PI / 180f;
        float rz = RotZ * MathF.PI / 180f;
        (float sx, float cx) = MathF.SinCos(rx);
        (float sy, float cy) = MathF.SinCos(ry);
        (float sz, float cz) = MathF.SinCos(rz);

        float r00 = cy * cz, r01 = cy * sz, r02 = -sy;
        float r10 = sx * sy * cz - cx * sz, r11 = sx * sy * sz + cx * cz, r12 = sx * cy;
        float r20 = cx * sy * cz + sx * sz, r21 = cx * sy * sz - sx * cz, r22 = cx * cy;

        (float, float, float) Mul(float vx, float vy, float vz) => (
            r00 * vx + r10 * vy + r20 * vz,
            r01 * vx + r11 * vy + r21 * vz,
            r02 * vx + r12 * vy + r22 * vz
        );

        var c0 = Mul(ScaleX, 0f, 0f);
        var c1 = Mul(SkewXY * ScaleY, ScaleY, 0f);
        var c2 = Mul(SkewXZ * ScaleZ, SkewYZ * ScaleZ, ScaleZ);
        return
        [
            c0.Item1, c0.Item2, c0.Item3, 0f,
            c1.Item1, c1.Item2, c1.Item3, 0f,
            c2.Item1, c2.Item2, c2.Item3, 0f,
            PosX, PosY, PosZ, 1f,
        ];
    }

    public static AffineTRS FromMat4(IReadOnlyList<float>? m)
    {
        if (m is null || m.Count != 16)
        {
            return new AffineTRS();
        }

        var res = new AffineTRS
        {
            PosX = m[12],
            PosY = m[13],
            PosZ = m[14],
        };

        static float Len((float X, float Y, float Z) v) => MathF.Sqrt(v.X * v.X + v.Y * v.Y + v.Z * v.Z);
        static float Dot((float X, float Y, float Z) a, (float X, float Y, float Z) b) =>
            a.X * b.X + a.Y * b.Y + a.Z * b.Z;

        var c0 = (X: m[0], Y: m[1], Z: m[2]);
        var c1 = (X: m[4], Y: m[5], Z: m[6]);
        var c2 = (X: m[8], Y: m[9], Z: m[10]);

        float sx = MathF.Max(Len(c0), 1e-4f);
        var u0 = (X: c0.X / sx, Y: c0.Y / sx, Z: c0.Z / sx);
        float d01 = Dot(u0, c1);
        var o1 = (X: c1.X - d01 * u0.X, Y: c1.Y - d01 * u0.Y, Z: c1.Z - d01 * u0.Z);
        float sy = MathF.Max(Len(o1), 1e-4f);
        var u1 = (X: o1.X / sy, Y: o1.Y / sy, Z: o1.Z / sy);
        float d02 = Dot(u0, c2);
        float d12 = Dot(u1, c2);
        var o2 = (
            X: c2.X - d02 * u0.X - d12 * u1.X,
            Y: c2.Y - d02 * u0.Y - d12 * u1.Y,
            Z: c2.Z - d02 * u0.Z - d12 * u1.Z
        );
        float sz = MathF.Max(Len(o2), 1e-4f);
        var u2 = (X: o2.X / sz, Y: o2.Y / sz, Z: o2.Z / sz);

        res.ScaleX = sx;
        res.ScaleY = sy;
        res.ScaleZ = sz;
        res.SkewXY = d01 / sy;
        res.SkewXZ = d02 / sz;
        res.SkewYZ = d12 / sz;

        float clamped = Math.Clamp(-u0.Z, -1f, 1f);
        res.RotY = MathF.Asin(clamped) * 180f / MathF.PI;
        res.RotX = MathF.Atan2(u1.Z, u2.Z) * 180f / MathF.PI;
        res.RotZ = MathF.Atan2(u0.Y, u0.X) * 180f / MathF.PI;
        return res;
    }

    public readonly bool Equals(AffineTRS other) =>
        PosX == other.PosX && PosY == other.PosY && PosZ == other.PosZ &&
        RotX == other.RotX && RotY == other.RotY && RotZ == other.RotZ &&
        ScaleX == other.ScaleX && ScaleY == other.ScaleY && ScaleZ == other.ScaleZ &&
        SkewXY == other.SkewXY && SkewXZ == other.SkewXZ && SkewYZ == other.SkewYZ;

    public override readonly bool Equals(object? obj) => obj is AffineTRS other && Equals(other);
    public override readonly int GetHashCode() => HashCode.Combine(PosX, PosY, PosZ, RotX, RotY, RotZ, ScaleX, ScaleY);
}
