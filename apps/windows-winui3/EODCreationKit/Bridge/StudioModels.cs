using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

public sealed record FfiEnvelope<T>(
    [property: JsonPropertyName("ok")] bool Ok,
    [property: JsonPropertyName("data")] T? Data,
    [property: JsonPropertyName("error")] string? Error
);

public sealed record RetailInstallStatus(
    [property: JsonPropertyName("disc_dir")] string? DiscDir,
    [property: JsonPropertyName("disc_valid")] bool DiscValid,
    [property: JsonPropertyName("eod_binary")] string? EodBinary,
    [property: JsonPropertyName("cache_dir")] string CacheDir,
    [property: JsonPropertyName("trk_count")] int TrkCount,
    [property: JsonPropertyName("car_count")] int CarCount,
    [property: JsonPropertyName("res_count")] int ResCount
);

public sealed record CatalogSummary(
    [property: JsonPropertyName("indexed")] bool Indexed,
    [property: JsonPropertyName("archives_scanned")] int ArchivesScanned,
    [property: JsonPropertyName("templates_count")] int TemplatesCount,
    [property: JsonPropertyName("objects_count")] int ObjectsCount,
    [property: JsonPropertyName("materials_count")] int MaterialsCount,
    [property: JsonPropertyName("textures_count")] int TexturesCount,
    [property: JsonPropertyName("decals_count")] int DecalsCount,
    [property: JsonPropertyName("object_categories")] List<string> ObjectCategories,
    [property: JsonPropertyName("elapsed_ms")] double ElapsedMs
);

public sealed record RetailTrackTemplate(
    [property: JsonPropertyName("stem")] string Stem,
    [property: JsonPropertyName("display_name")] string DisplayName,
    [property: JsonPropertyName("archive_rel")] string ArchiveRel,
    [property: JsonPropertyName("sha256")] string Sha256,
    [property: JsonPropertyName("has_scene")] bool HasScene,
    [property: JsonPropertyName("has_collision")] bool HasCollision,
    [property: JsonPropertyName("has_ai_routes")] bool HasAiRoutes,
    [property: JsonPropertyName("model_count")] int ModelCount,
    [property: JsonPropertyName("texture_count")] int TextureCount
)
{
    public string Id => Stem;
    public string SummaryLabel =>
        $"{ModelCount} {(ModelCount == 1 ? "model" : "models")} · {TextureCount} {(TextureCount == 1 ? "texture" : "textures")}";
}

public enum AssetTab
{
    Objects,
    Materials,
    Textures,
    Decals,
}

public static class AssetTabExtensions
{
    public static string WireValue(this AssetTab tab) => tab switch
    {
        AssetTab.Objects => "objects",
        AssetTab.Materials => "materials",
        AssetTab.Textures => "textures",
        AssetTab.Decals => "decals",
        _ => "objects",
    };

    public static string Title(this AssetTab tab) => tab switch
    {
        AssetTab.Objects => "Objects",
        AssetTab.Materials => "Materials",
        AssetTab.Textures => "Textures",
        AssetTab.Decals => "Decals",
        _ => "Objects",
    };

    public static string FluentGlyph(this AssetTab tab) => tab switch
    {
        AssetTab.Objects => "\uF158",
        AssetTab.Materials => "\uE790",
        AssetTab.Textures => "\uEB9F",
        AssetTab.Decals => "\uE8B9",
        _ => "\uF158",
    };
}

public sealed record AssetSearchItem(
    [property: JsonPropertyName("tab")] AssetTab Tab,
    [property: JsonPropertyName("key")] string Key,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("category")] string Category,
    [property: JsonPropertyName("archive_rel")] string ArchiveRel,
    [property: JsonPropertyName("detail")] string Detail,
    [property: JsonPropertyName("thumb_archive_rel")] string? ThumbArchiveRel,
    [property: JsonPropertyName("thumb_member")] string? ThumbMember
)
{
    public string Id => Key;

    public string CategoryGlyph => Tab switch
    {
        AssetTab.Textures => "\uEB9F",
        AssetTab.Decals => "\uE8B9",
        AssetTab.Materials => "\uE790",
        _ when Category.Contains("Sky", StringComparison.OrdinalIgnoreCase) => "\uE753",
        _ when Category.Contains("Vehicle", StringComparison.OrdinalIgnoreCase) => "\uE804",
        _ when Category.Contains("Foliage", StringComparison.OrdinalIgnoreCase) => "\uE9C0",
        _ when Category.Contains("Barrier", StringComparison.OrdinalIgnoreCase) => "\uE819",
        _ when Category.Contains("Structure", StringComparison.OrdinalIgnoreCase) => "\uEC06",
        _ when Category.Contains("Ramp", StringComparison.OrdinalIgnoreCase) => "\uE74A",
        _ => "\uF158",
    };
}

public sealed record AssetSearchResult(
    [property: JsonPropertyName("tab")] AssetTab Tab,
    [property: JsonPropertyName("total_in_tab")] int TotalInTab,
    [property: JsonPropertyName("matched_count")] int MatchedCount,
    [property: JsonPropertyName("items")] List<AssetSearchItem> Items
);

public sealed record ProjectCardSummary(
    [property: JsonPropertyName("bundle_dir")] string BundleDir,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("slug")] string Slug,
    [property: JsonPropertyName("description")] string Description,
    [property: JsonPropertyName("author")] string Author,
    [property: JsonPropertyName("version")] string Version,
    [property: JsonPropertyName("track_count")] int TrackCount,
    [property: JsonPropertyName("active_track_id")] string? ActiveTrackId
)
{
    public string Id => BundleDir;
    public string VersionTag => $"v{Version}";
    public string AuthorAndTracks =>
        $"{Author} · {TrackCount} track{(TrackCount == 1 ? "" : "s")}";
}

public sealed record CommandOutcome(
    [property: JsonPropertyName("message")] string Message,
    [property: JsonPropertyName("bundle_dir")] string? BundleDir,
    [property: JsonPropertyName("dirty")] bool Dirty
);

internal sealed record RetailStatusPayload([property: JsonPropertyName("status")] RetailInstallStatus Status);
internal sealed record CatalogSummaryPayload([property: JsonPropertyName("summary")] CatalogSummary Summary);
internal sealed record TemplatesPayload([property: JsonPropertyName("templates")] List<RetailTrackTemplate> Templates);
internal sealed record AssetsPayload([property: JsonPropertyName("result")] AssetSearchResult Result);
internal sealed record ProjectsPayload(
    [property: JsonPropertyName("projects_dir")] string ProjectsDir,
    [property: JsonPropertyName("projects")] List<ProjectCardSummary> Projects
);
internal sealed record ThumbnailPayload([property: JsonPropertyName("png_path")] string PngPath);

public abstract record TrackOriginSpec
{
    public sealed record Blank(string Preset) : TrackOriginSpec;

    public sealed record Template(
        string Environment,
        string Route,
        bool CopyPlacedObjects,
        bool CopyFoliagePaint
    ) : TrackOriginSpec;

    public Dictionary<string, object?> ToJsonObject() => this switch
    {
        Blank b => new Dictionary<string, object?>
        {
            ["kind"] = "blank",
            ["initial_ground_plane"] = new Dictionary<string, object?> { ["preset"] = b.Preset },
        },
        Template t => new Dictionary<string, object?>
        {
            ["kind"] = "template",
            ["environment"] = t.Environment,
            ["route"] = t.Route,
            ["copy_placed_objects"] = t.CopyPlacedObjects,
            ["copy_foliage_paint"] = t.CopyFoliagePaint,
        },
        _ => new Dictionary<string, object?> { ["kind"] = "blank" },
    };
}
