using EODCreationKit.Bridge;

namespace EODCreationKit.State;

/// What the mouse does on the picture in each editing mode, and with which settings.
/// ledger: WF2-TERRAIN-01
public sealed class EditTools : ObservableBase
{
    public enum GroundKind
    {
        Paint,
        Raise,
        Lower,
        Smooth,
        Flatten,
        Ramp,
        Hole,
        Fill,
    }

    public enum PlantsKind
    {
        Paint,
        Erase,
        Drop,
    }

    public enum RacePartKind
    {
        StartLine,
        Checkpoint,
        PitPoint,
        Obstacle,
    }

    public enum NewLineKind
    {
        Decal,
        Spline,
        MainRoute,
        AltRoute,
    }

    private GroundKind _ground = GroundKind.Paint;
    private string _paintBrush = "circle";
    private float _paintSize = 8f;
    private float _paintOpacity = 0.6f;
    private float _paintFalloff = 0.5f;
    private int _smoothSize = 3;
    private int _layer = 1;
    private float _sculptSize = 12f;
    private float _sculptFalloff = 0.5f;
    private float _sculptSpeed = 4f;
    private float _sculptStrength = 0.6f;

    private PlantsKind _plants = PlantsKind.Paint;
    private List<AssetSearchItem> _plantKinds = [];
    private float _plantSize = 10f;
    private float _plantDensity = 3f;
    private float _plantSlope = 35f;
    private float _plantMinScale = 0.8f;
    private float _plantMaxScale = 1.2f;

    private RacePartKind? _racePart;
    private List<TrackIssue>? _issues;

    private PathRef? _path;
    private int? _point;
    private NewLineKind? _starting;
    private bool _drawing;
    private float _lineWidth = 3f;
    private float _roadWidth = 10f;
    private string? _lineMaterial;

    public Action Changed { get; set; } = static () => { };

    public GroundKind Ground { get => _ground; set { if (SetProperty(ref _ground, value)) Changed(); } }
    public string PaintBrush { get => _paintBrush; set { if (SetProperty(ref _paintBrush, value)) Changed(); } }
    public float PaintSize { get => _paintSize; set { if (SetProperty(ref _paintSize, value)) Changed(); } }
    public float PaintOpacity { get => _paintOpacity; set { if (SetProperty(ref _paintOpacity, value)) Changed(); } }
    public float PaintFalloff { get => _paintFalloff; set { if (SetProperty(ref _paintFalloff, value)) Changed(); } }
    public int SmoothSize { get => _smoothSize; set { if (SetProperty(ref _smoothSize, value)) Changed(); } }
    public int Layer { get => _layer; set { if (SetProperty(ref _layer, value)) Changed(); } }
    public float SculptSize { get => _sculptSize; set { if (SetProperty(ref _sculptSize, value)) Changed(); } }
    public float SculptFalloff { get => _sculptFalloff; set { if (SetProperty(ref _sculptFalloff, value)) Changed(); } }
    public float SculptSpeed { get => _sculptSpeed; set { if (SetProperty(ref _sculptSpeed, value)) Changed(); } }
    public float SculptStrength { get => _sculptStrength; set { if (SetProperty(ref _sculptStrength, value)) Changed(); } }

    public PlantsKind Plants { get => _plants; set { if (SetProperty(ref _plants, value)) Changed(); } }
    public List<AssetSearchItem> PlantKinds { get => _plantKinds; set { _plantKinds = value; OnPropertyChanged(); Changed(); } }
    public float PlantSize { get => _plantSize; set { if (SetProperty(ref _plantSize, value)) Changed(); } }
    public float PlantDensity { get => _plantDensity; set { if (SetProperty(ref _plantDensity, value)) Changed(); } }
    public float PlantSlope { get => _plantSlope; set { if (SetProperty(ref _plantSlope, value)) Changed(); } }
    public float PlantMinScale { get => _plantMinScale; set { if (SetProperty(ref _plantMinScale, value)) Changed(); } }
    public float PlantMaxScale { get => _plantMaxScale; set { if (SetProperty(ref _plantMaxScale, value)) Changed(); } }

    public RacePartKind? RacePart { get => _racePart; set { if (SetProperty(ref _racePart, value)) Changed(); } }
    public List<TrackIssue>? Issues { get => _issues; set => SetProperty(ref _issues, value); }

    public PathRef? Path { get => _path; set { if (SetProperty(ref _path, value)) { OnPropertyChanged(nameof(IsDrawing)); Changed(); } } }
    public int? Point { get => _point; set => SetProperty(ref _point, value); }
    public NewLineKind? Starting { get => _starting; set { if (SetProperty(ref _starting, value)) { OnPropertyChanged(nameof(IsDrawing)); Changed(); } } }
    public bool Drawing { get => _drawing; set { if (SetProperty(ref _drawing, value)) { OnPropertyChanged(nameof(IsDrawing)); Changed(); } } }
    public float LineWidth { get => _lineWidth; set { if (SetProperty(ref _lineWidth, value)) Changed(); } }
    public float RoadWidth { get => _roadWidth; set { if (SetProperty(ref _roadWidth, value)) Changed(); } }
    public string? LineMaterial { get => _lineMaterial; set { if (SetProperty(ref _lineMaterial, value)) Changed(); } }

    public bool IsDrawing => _drawing || _starting.HasValue;

    public void ForgetLine()
    {
        _path = null;
        _point = null;
        _starting = null;
        _drawing = false;
        _racePart = null;
        OnPropertyChanged(nameof(Path));
        OnPropertyChanged(nameof(Point));
        OnPropertyChanged(nameof(Starting));
        OnPropertyChanged(nameof(Drawing));
        OnPropertyChanged(nameof(RacePart));
        OnPropertyChanged(nameof(IsDrawing));
        Changed();
    }

    public Dictionary<string, object?> Body(TrackEditMode mode) => mode switch
    {
        TrackEditMode.TerrainPaint => BuildGroundTool(),
        TrackEditMode.FoliagePaint => BuildPlantTool(),
        TrackEditMode.Navigation when _racePart.HasValue => new Dictionary<string, object?>
        {
            ["tool"] = "nav",
            ["pick"] = RacePartWire(_racePart.Value),
        },
        TrackEditMode.Navigation => BuildLineTool(),
        TrackEditMode.TerrainDecals => BuildLineTool(),
        TrackEditMode.SceneEdit => _path is null && !IsDrawing
            ? new Dictionary<string, object?> { ["tool"] = "none" }
            : BuildLineTool(),
        _ => new Dictionary<string, object?> { ["tool"] = "none" },
    };

    private Dictionary<string, object?> BuildGroundTool() => _ground switch
    {
        GroundKind.Paint => new()
        {
            ["tool"] = "paint",
            ["brush"] = _paintBrush,
            ["layer_index"] = _layer,
            ["radius_m"] = _paintSize,
            ["opacity"] = _paintOpacity,
            ["falloff"] = _paintFalloff,
            ["smooth_size"] = _smoothSize,
        },
        GroundKind.Hole or GroundKind.Fill => new()
        {
            ["tool"] = "hole",
            ["radius_m"] = _sculptSize,
            ["punch"] = _ground == GroundKind.Hole,
        },
        GroundKind.Raise or GroundKind.Lower => new()
        {
            ["tool"] = "sculpt",
            ["sculpt"] = GroundWire(_ground),
            ["radius_m"] = _sculptSize,
            ["strength"] = _sculptSpeed,
            ["falloff"] = _sculptFalloff,
        },
        _ => new()
        {
            ["tool"] = "sculpt",
            ["sculpt"] = GroundWire(_ground),
            ["radius_m"] = _sculptSize,
            ["strength"] = _sculptStrength,
            ["falloff"] = _sculptFalloff,
        },
    };

    private Dictionary<string, object?> BuildPlantTool() => _plants switch
    {
        PlantsKind.Paint => new()
        {
            ["tool"] = "plant",
            ["asset_keys"] = _plantKinds.Select(k => k.Key).ToArray(),
            ["radius_m"] = _plantSize,
            ["density"] = _plantDensity,
            ["max_slope_deg"] = _plantSlope,
            ["min_scale"] = MathF.Min(_plantMinScale, _plantMaxScale),
            ["max_scale"] = MathF.Max(_plantMinScale, _plantMaxScale),
        },
        PlantsKind.Erase => new() { ["tool"] = "unplant", ["radius_m"] = _plantSize },
        _ => new() { ["tool"] = "drop_plants", ["radius_m"] = _plantSize },
    };

    private Dictionary<string, object?> BuildLineTool()
    {
        var body = new Dictionary<string, object?> { ["tool"] = "path", ["drawing"] = _drawing };
        if (_path is not null) body["path"] = _path.ToBody();
        if (!_starting.HasValue) return body;

        var start = new Dictionary<string, object?> { ["kind"] = NewLineWire(_starting.Value) };
        if (_starting.Value == NewLineKind.Decal)
        {
            start["name"] = "Decal";
            start["width_m"] = _lineWidth;
            if (_lineMaterial is not null) start["material_key"] = _lineMaterial;
        }
        else if (_starting.Value == NewLineKind.Spline)
        {
            start["name"] = "Spline";
            start["width_m"] = _roadWidth;
            start["conformation"] = RoadShape.CutAndFill.WireValue();
        }
        body["start"] = start;
        return body;
    }

    public bool TurnWheel(float clicks, bool density, TrackEditMode mode)
    {
        float grow = MathF.Pow(1.12f, clicks);
        static float Resize(float v, float factor) => Math.Clamp(v * factor, 0.5f, 80f);

        if (mode == TrackEditMode.TerrainPaint)
        {
            if (density) return false;
            if (_ground == GroundKind.Paint) PaintSize = Resize(PaintSize, grow);
            else SculptSize = Resize(SculptSize, grow);
            return true;
        }
        if (mode == TrackEditMode.FoliagePaint)
        {
            if (density) PlantDensity = Math.Clamp(PlantDensity * grow, 0.1f, 20f);
            else PlantSize = Resize(PlantSize, grow);
            return true;
        }
        return false;
    }

    public string Hint(TrackEditMode mode)
    {
        if (mode is TrackEditMode.SceneEdit or TrackEditMode.TerrainDecals or TrackEditMode.Navigation)
        {
            if (IsDrawing) return "Click adds points · Click the first point closes a loop · Enter or right-click ends";
            if (_racePart.HasValue)
            {
                return _racePart.Value switch
                {
                    RacePartKind.StartLine => "Click a road point to start and finish there · Esc ends",
                    RacePartKind.Checkpoint => "Click a road point to add or remove a checkpoint · Esc ends",
                    RacePartKind.PitPoint => "Click the ground to place the pit point · Esc ends",
                    RacePartKind.Obstacle => "Click the ground to mark an obstacle, click it again to remove it · Esc ends",
                    _ => "Esc ends",
                };
            }
            if (_path is not null)
            {
                return "Drag points to bend the line · Alt+click on the line adds a point · Delete removes the chosen point · Esc ends";
            }
        }
        return mode switch
        {
            TrackEditMode.SceneEdit => "Click selects · Drag moves · Pull a colored handle for one direction · Ctrl+drag follows ground · Right-mouse + WASD flies · F frames · F4 drives",
            TrackEditMode.TerrainPaint when _ground == GroundKind.Ramp => "Drag from the bottom of the ramp to its top · Shift+wheel sets the width",
            TrackEditMode.TerrainPaint => "Hold left-mouse on the ground · Shift+wheel sets size · One stroke is one Undo step",
            TrackEditMode.FoliagePaint => "Hold left-mouse on the ground · Shift+wheel sets size · Ctrl+wheel sets density",
            TrackEditMode.TerrainDecals => "Click a decal to edit it, or select New decal to draw one",
            TrackEditMode.Navigation => "Click a route to edit it, or draw a new one with the tools above",
            _ => string.Empty,
        };
    }

    public static string GroundTitle(GroundKind g) => g switch
    {
        GroundKind.Paint => "Paint",
        GroundKind.Raise => "Raise",
        GroundKind.Lower => "Lower",
        GroundKind.Smooth => "Smooth",
        GroundKind.Flatten => "Flatten",
        GroundKind.Ramp => "Ramp",
        GroundKind.Hole => "Cut Hole",
        GroundKind.Fill => "Close Hole",
        _ => "Paint",
    };

    public static string GroundGlyph(GroundKind g) => g switch
    {
        GroundKind.Paint => "\uE790",
        GroundKind.Raise => "\uE74A",
        GroundKind.Lower => "\uE74B",
        GroundKind.Smooth => "\uE81E",
        GroundKind.Flatten => "\uE89F",
        GroundKind.Ramp => "\uE70E",
        GroundKind.Hole => "\uEA3A",
        GroundKind.Fill => "\uEA3B",
        _ => "\uE790",
    };

    public static string GroundWire(GroundKind g) => g.ToString().ToLowerInvariant();

    public static string PlantsTitle(PlantsKind p) => p switch
    {
        PlantsKind.Paint => "Paint",
        PlantsKind.Erase => "Erase",
        PlantsKind.Drop => "Drop to Ground",
        _ => "Paint",
    };

    public static string PlantsGlyph(PlantsKind p) => p switch
    {
        PlantsKind.Paint => "\uE9C0",
        PlantsKind.Erase => "\uE75C",
        PlantsKind.Drop => "\uE74B",
        _ => "\uE9C0",
    };

    public static string RacePartTitle(RacePartKind r) => r switch
    {
        RacePartKind.StartLine => "Start Line",
        RacePartKind.Checkpoint => "Checkpoint",
        RacePartKind.PitPoint => "Pit Point",
        RacePartKind.Obstacle => "Obstacle",
        _ => "Checkpoint",
    };

    public static string RacePartGlyph(RacePartKind r) => r switch
    {
        RacePartKind.StartLine => "\uE7C1",
        RacePartKind.Checkpoint => "\uE7C1",
        RacePartKind.PitPoint => "\uE908",
        RacePartKind.Obstacle => "\uE7BA",
        _ => "\uE7C1",
    };

    public static string RacePartWire(RacePartKind r) => r switch
    {
        RacePartKind.StartLine => "start_line",
        RacePartKind.Checkpoint => "checkpoint",
        RacePartKind.PitPoint => "pit_point",
        RacePartKind.Obstacle => "obstacle",
        _ => "checkpoint",
    };

    public static string NewLineWire(NewLineKind k) => k switch
    {
        NewLineKind.Decal => "decal",
        NewLineKind.Spline => "spline",
        NewLineKind.MainRoute => "main_route",
        NewLineKind.AltRoute => "alt_route",
        _ => "spline",
    };
}
