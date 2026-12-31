using EODCreationKit.Bridge;

namespace EODCreationKit.State;

public enum SidebarSection
{
    Home,
    MyProjects,
    AssetLibrary,
}

public abstract record NewProjectInitialMode
{
    public sealed record Blank : NewProjectInitialMode;
    public sealed record Template(RetailTrackTemplate? Selected) : NewProjectInitialMode;
}

/// Primary observable application state mirroring `StudioAppModel.swift` 1:1.
/// ledger: WF2-START-01
public sealed partial class StudioAppModel : ObservableBase, IDisposable
{
    private SidebarSection _selectedSection = SidebarSection.Home;
    private bool _inspectorPresented;
    private RetailInstallStatus? _retailStatus;
    private CatalogSummary? _catalogSummary;
    private List<RetailTrackTemplate> _templates = [];
    private string _projectsDir = string.Empty;
    private List<ProjectCardSummary> _projects = [];

    private AssetTab _activeTab = AssetTab.Objects;
    private string _assetSearchText = string.Empty;
    private string? _selectedCategory;
    private AssetSearchResult? _assetResult;
    private AssetSearchItem? _selectedAsset;
    private ProjectCardSummary? _selectedProject;

    private ActiveSceneSnapshot? _activeScene;
    private ulong? _selectedEntityId;
    private EntityLayer _placementLayer = EntityLayer.Permanent;
    private bool _lobbyBusy;
    private bool _showAssetDrawer = true;
    private LiveSessionStatus? _liveStatus;
    private DeltaSyncReport? _lastDeltaSync;
    private int _dragTick;
    private string? _hoveredName;
    private int? _hotHandle;
    private AssetSearchItem? _draggedAsset;
    private bool _libraryDragCancelled;
    private bool _sceneViewRuns;
    private bool _gameHasScene;
    private int _resyncFailures;
    private bool _isLaunchingLive;
    private FreecamPose _freecamPose = new();
    private int _cameraSyncToken;
    private OverlayFrame _overlayFrame = OverlayFrame.Empty;
    private float _viewportAspect = 16f / 9f;
    private (float X, float Y) _pictureScale = (1f, 1f);
    private bool _viewportFocused;

    private bool _showNewProjectDialog;
    private NewProjectInitialMode _newProjectMode = new NewProjectInitialMode.Blank();
    private ProjectCardSummary? _projectPendingTrash;
    private bool _isIndexing;
    private string? _statusBanner;
    private string? _errorBanner;

    private CancellationTokenSource? _searchCts;
    private CancellationTokenSource? _bannerCts;
    private CancellationTokenSource? _livePollCts;
    private readonly Dictionary<string, string> _thumbPathCache = new(StringComparer.Ordinal);

    public StudioClient Client { get; } = new();
    public IUiDispatcher Dispatcher { get; }
    public EditTools Tools { get; } = new();
    public AssistantModel Assistant { get; }
    public ViewportPointer Pointer { get; }
    public float[]? LookedAt { get; set; }
    public Action FocusViewportRequested { get; set; } = static () => { };
    public Func<(float U, float V)?> CursorOnPicture { get; set; } = static () => null;

    public StudioAppModel(IUiDispatcher? dispatcher = null)
    {
        Dispatcher = dispatcher ?? InlineUiDispatcher.Instance;
        Assistant = new AssistantModel(Client);
        Pointer = new ViewportPointer(this);
        Tools.Changed = ApplyTool;
    }

    public void Dispose()
    {
        _livePollCts?.Cancel();
        _searchCts?.Cancel();
        _bannerCts?.Cancel();
        Assistant.Leave();
        Client.Dispose();
    }

    public SidebarSection SelectedSection { get => _selectedSection; set => SetProperty(ref _selectedSection, value); }
    public bool InspectorPresented { get => _inspectorPresented; set => SetProperty(ref _inspectorPresented, value); }
    public RetailInstallStatus? RetailStatus { get => _retailStatus; set => SetProperty(ref _retailStatus, value); }
    public CatalogSummary? CatalogSummary { get => _catalogSummary; set => SetProperty(ref _catalogSummary, value); }
    public List<RetailTrackTemplate> Templates { get => _templates; set => SetProperty(ref _templates, value); }
    public string ProjectsDir { get => _projectsDir; set => SetProperty(ref _projectsDir, value); }
    public List<ProjectCardSummary> Projects { get => _projects; set => SetProperty(ref _projects, value); }

    public AssetTab ActiveTab { get => _activeTab; set => SetProperty(ref _activeTab, value); }
    public string AssetSearchText { get => _assetSearchText; set => SetProperty(ref _assetSearchText, value); }
    public string? SelectedCategory { get => _selectedCategory; set => SetProperty(ref _selectedCategory, value); }
    public AssetSearchResult? AssetResult { get => _assetResult; set => SetProperty(ref _assetResult, value); }
    public AssetSearchItem? SelectedAsset { get => _selectedAsset; set => SetProperty(ref _selectedAsset, value); }
    public ProjectCardSummary? SelectedProject { get => _selectedProject; set => SetProperty(ref _selectedProject, value); }

    public ActiveSceneSnapshot? ActiveScene
    {
        get => _activeScene;
        set
        {
            if (SetProperty(ref _activeScene, value))
            {
                OnPropertyChanged(nameof(IsEditingTrack));
                OnPropertyChanged(nameof(SelectedEntity));
                OnPropertyChanged(nameof(ChosenPath));
            }
        }
    }

    public ulong? SelectedEntityId
    {
        get => _selectedEntityId;
        set
        {
            if (SetProperty(ref _selectedEntityId, value))
            {
                OnPropertyChanged(nameof(SelectedEntity));
                if (value.HasValue && _activeScene?.Mode == TrackEditMode.SceneEdit) Tools.ForgetLine();
                Pointer.Send(new ViewportPointer.Step.Select(value));
                _ = RefreshOverlayFrameAsync();
            }
        }
    }

    public EntityLayer PlacementLayer { get => _placementLayer; set => SetProperty(ref _placementLayer, value); }
    public bool LobbyBusy { get => _lobbyBusy; set => SetProperty(ref _lobbyBusy, value); }
    public bool ShowAssetDrawer { get => _showAssetDrawer; set => SetProperty(ref _showAssetDrawer, value); }
    public LiveSessionStatus? LiveStatus { get => _liveStatus; set => SetProperty(ref _liveStatus, value); }
    public DeltaSyncReport? LastDeltaSync { get => _lastDeltaSync; set => SetProperty(ref _lastDeltaSync, value); }
    public int DragTick { get => _dragTick; set => SetProperty(ref _dragTick, value); }
    public string? HoveredName { get => _hoveredName; set => SetProperty(ref _hoveredName, value); }
    public int? HotHandle { get => _hotHandle; set => SetProperty(ref _hotHandle, value); }
    public AssetSearchItem? DraggedAsset { get => _draggedAsset; set => SetProperty(ref _draggedAsset, value); }
    public bool SceneViewRuns { get => _sceneViewRuns; set => SetProperty(ref _sceneViewRuns, value); }
    public bool IsLaunchingLive { get => _isLaunchingLive; set => SetProperty(ref _isLaunchingLive, value); }
    public FreecamPose FreecamPose { get => _freecamPose; set => SetProperty(ref _freecamPose, value); }
    public int CameraSyncToken { get => _cameraSyncToken; set => SetProperty(ref _cameraSyncToken, value); }
    public OverlayFrame OverlayFrame { get => _overlayFrame; set => SetProperty(ref _overlayFrame, value); }
    public float ViewportAspect { get => _viewportAspect; set => SetProperty(ref _viewportAspect, value); }
    public (float X, float Y) PictureScale { get => _pictureScale; set => SetProperty(ref _pictureScale, value); }
    public bool ViewportFocused { get => _viewportFocused; set => SetProperty(ref _viewportFocused, value); }

    public bool IsEditingTrack => _activeScene is not null;
    public SceneEntity? SelectedEntity =>
        _selectedEntityId.HasValue ? _activeScene?.Entities.FirstOrDefault(e => e.Id == _selectedEntityId.Value) : null;

    public bool ShowNewProjectDialog { get => _showNewProjectDialog; set => SetProperty(ref _showNewProjectDialog, value); }
    public NewProjectInitialMode NewProjectMode { get => _newProjectMode; set => SetProperty(ref _newProjectMode, value); }
    public ProjectCardSummary? ProjectPendingTrash { get => _projectPendingTrash; set => SetProperty(ref _projectPendingTrash, value); }
    public bool IsIndexing { get => _isIndexing; set => SetProperty(ref _isIndexing, value); }
    public string? StatusBanner { get => _statusBanner; set => SetProperty(ref _statusBanner, value); }
    public string? ErrorBanner { get => _errorBanner; set => SetProperty(ref _errorBanner, value); }

    public void ShowStatusToast(string message, bool autoDismiss = true)
    {
        _bannerCts?.Cancel();
        StatusBanner = message;
        if (!autoDismiss) return;
        var cts = new CancellationTokenSource();
        _bannerCts = cts;
        _ = Task.Run(async () =>
        {
            try
            {
                await Task.Delay(TimeSpan.FromSeconds(3), cts.Token);
                Dispatcher.Post(() => StatusBanner = null);
            }
            catch (OperationCanceledException) { }
        });
    }

    public async Task BootstrapAsync()
    {
        try
        {
            var status = await Client.DetectRetailAsync();
            var summary = await Client.CatalogSummaryAsync();
            var projData = await Client.ListProjectsAsync();
            RetailStatus = status;
            CatalogSummary = summary;
            ProjectsDir = projData.ProjectsDir;
            Projects = projData.Projects;

            if (summary.Indexed) await LoadIndexedDataAsync();
            else if (status.DiscValid) await ReindexRetailAssetsAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task ReindexRetailAssetsAsync()
    {
        if (IsIndexing) return;
        IsIndexing = true;
        ErrorBanner = null;
        ShowStatusToast("Indexing retail archives in Rust...", autoDismiss: false);
        try
        {
            var outcome = await Client.IndexRetailAssetsAsync();
            ShowStatusToast(outcome.Message);
            CatalogSummary = await Client.CatalogSummaryAsync();
            await LoadIndexedDataAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
            StatusBanner = null;
        }
        finally
        {
            IsIndexing = false;
        }
    }

    public async Task LoadIndexedDataAsync()
    {
        try
        {
            Templates = await Client.ListTemplatesAsync();
            await RefreshAssetsNowAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public void ScheduleAssetSearch()
    {
        _searchCts?.Cancel();
        var cts = new CancellationTokenSource();
        _searchCts = cts;
        _ = Task.Run(async () =>
        {
            try
            {
                await Task.Delay(90, cts.Token);
                Dispatcher.Post(() => _ = RefreshAssetsNowAsync());
            }
            catch (OperationCanceledException) { }
        });
    }

    public async Task RefreshAssetsNowAsync()
    {
        var tab = ActiveTab;
        string query = AssetSearchText;
        string? cat = tab == AssetTab.Objects ? SelectedCategory : null;
        try
        {
            var res = await Client.QueryAssetsAsync(tab, query, cat, limit: 240);
            AssetResult = res;
            if (SelectedAsset is not null && !res.Items.Contains(SelectedAsset))
            {
                SelectedAsset = res.Items.FirstOrDefault();
            }
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public void OpenNewProject(NewProjectInitialMode mode)
    {
        NewProjectMode = mode;
        ShowNewProjectDialog = true;
    }

    public async Task<bool> CreateProjectAsync(
        string name,
        string description,
        string author,
        string version,
        string trackName,
        string gameMode,
        string weather,
        TrackOriginSpec origin)
    {
        try
        {
            string dir = string.IsNullOrWhiteSpace(ProjectsDir)
                ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "EODCreationKit", "Projects")
                : ProjectsDir;
            var outcome = await Client.CreateProjectAsync(dir, name, description, author, version, trackName, gameMode, weather, origin);
            ShowStatusToast($"Created {name}");
            ErrorBanner = null;
            var projData = await Client.ListProjectsAsync();
            ProjectsDir = projData.ProjectsDir;
            Projects = projData.Projects;
            SelectedProject = Projects.FirstOrDefault(p => p.BundleDir == outcome.BundleDir);
            ActiveScene = await Client.ActiveSceneSnapshotAsync();
            SelectedEntityId = null;
            InspectorPresented = true;
            return true;
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
            return false;
        }
    }

    public async Task OpenProjectAsync(ProjectCardSummary project)
    {
        try
        {
            _ = await Client.OpenProjectAsync(project.BundleDir);
            SelectedProject = project;
            ActiveScene = await Client.ActiveSceneSnapshotAsync();
            SelectedEntityId = null;
            InspectorPresented = true;
            ShowStatusToast($"Opened {project.Name}");
            ErrorBanner = null;
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public void ReturnToStartScreen()
    {
        _livePollCts?.Cancel();
        Assistant.Leave();
        ActiveScene = null;
        Tools.ForgetLine();
        SelectedEntityId = null;
        InspectorPresented = false;
    }

    public async Task RefreshActiveSceneAsync()
    {
        try
        {
            var snap = await Client.ActiveSceneSnapshotAsync();
            ActiveScene = snap;
            if (SelectedEntityId.HasValue && snap.Entities.All(e => e.Id != SelectedEntityId.Value))
            {
                SelectedEntityId = null;
            }
            if (Tools.Path is not null && snap.Paths.All(p => p.Path != Tools.Path))
            {
                Tools.ForgetLine();
            }
            await FlushPendingDeltasIfLiveAsync();
            Pointer.Send(new ViewportPointer.Step.Select(SelectedEntityId));
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task SetTrackEditModeAsync(TrackEditMode mode)
    {
        try
        {
            _ = await Client.SetTrackEditModeAsync(mode);
            Tools.ForgetLine();
            InspectorPresented = true;
            await RefreshActiveSceneAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task SpawnRetailAssetAsync(AssetSearchItem item, float[]? worldPos = null)
    {
        try
        {
            float[] pos = worldPos ?? FreecamPose.RaycastCursorPlacement(0.5f, 0.5f, MathF.Max(0.2f, ViewportAspect));
            var trs = new AffineTRS { PosX = pos[0], PosY = pos[1], PosZ = pos[2] };
            var outcome = await Client.SpawnEntityAsync(item.Name, EntityKind.AssetProp, PlacementLayer, item.Key, trs.ToMat4());
            await RefreshActiveSceneAsync();
            SelectedEntityId = ActiveScene?.Entities.LastOrDefault()?.Id;
            InspectorPresented = true;
            FocusViewportRequested();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task SpawnBarrierAsync(EntityKind kind)
    {
        try
        {
            bool isHeight = kind == EntityKind.InvisibleHeightBarrier;
            float[]? spot = LiveStatus?.Connected == true
                ? (await Pointer.Link.RunAsync("place_at", new() { ["u"] = 0.5f, ["v"] = 0.5f })).Pos
                : null;
            float[] ground = spot ?? FreecamPose.RaycastCursorPlacement(0.5f, 0.5f, MathF.Max(0.2f, ViewportAspect));
            var trs = new AffineTRS
            {
                PosX = ground[0],
                PosY = ground[1] + (isHeight ? 18f : 0f),
                PosZ = ground[2],
                ScaleX = isHeight ? 40f : 12f,
                ScaleY = isHeight ? 1f : 4f,
                ScaleZ = isHeight ? 40f : 1f,
            };
            var outcome = await Client.SpawnEntityAsync(
                isHeight ? "Height Barrier" : "Track Barrier",
                kind,
                EntityLayer.Permanent,
                null,
                trs.ToMat4());
            await RefreshActiveSceneAsync();
            SelectedEntityId = ActiveScene?.Entities.LastOrDefault()?.Id;
            InspectorPresented = true;
            FocusViewportRequested();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task ApplyTransformAsync(ulong entityId, AffineTRS trs)
    {
        try
        {
            _ = await Client.SetEntityTransformAsync(entityId, trs.ToMat4());
            await RefreshActiveSceneAsync();
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task UpdateEntityMetaAsync(ulong entityId, string? name = null, bool? visible = null, bool? frozen = null, EntityLayer? layer = null)
    {
        try
        {
            _ = await Client.UpdateEntityMetaAsync(entityId, name, visible, frozen, layer);
            await RefreshActiveSceneAsync();
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task DuplicateEntityAsync(ulong entityId)
    {
        try
        {
            var outcome = await Client.DuplicateEntityAsync(entityId);
            await RefreshActiveSceneAsync();
            SelectedEntityId = ActiveScene?.Entities.LastOrDefault()?.Id;
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task DeleteEntityAsync(ulong entityId)
    {
        try
        {
            var outcome = await Client.DeleteEntityAsync(entityId);
            await RefreshActiveSceneAsync();
            ShowStatusToast(outcome.Message);
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task CleanChaosAsync()
    {
        try { ShowStatusToast((await Client.CleanChaosAsync()).Message); await RefreshActiveSceneAsync(); }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task SaveCurrentModeAsync()
    {
        try { ShowStatusToast((await Client.SaveCurrentModeAsync()).Message); await RefreshActiveSceneAsync(); }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task SaveAllAsync()
    {
        try { ShowStatusToast((await Client.SaveAllAsync()).Message); await RefreshActiveSceneAsync(); }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task UndoAsync()
    {
        try { ShowStatusToast((await Client.UndoAsync()).Message); await RefreshActiveSceneAsync(); }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task RedoAsync()
    {
        try { ShowStatusToast((await Client.RedoAsync()).Message); await RefreshActiveSceneAsync(); }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task ConfirmTrashAsync(ProjectCardSummary project)
    {
        try
        {
            _ = await Client.RemoveProjectToTrashAsync(project.BundleDir);
            ShowStatusToast($"Moved {project.Name} to Trash");
            ProjectPendingTrash = null;
            if (SelectedProject == project) SelectedProject = null;
            Projects = (await Client.ListProjectsAsync()).Projects;
        }
        catch (Exception ex) { ErrorBanner = ex.Message; }
    }

    public async Task<string?> LoadThumbnailPathAsync(AssetSearchItem item)
    {
        if (_thumbPathCache.TryGetValue(item.Id, out string? cached) && File.Exists(cached))
        {
            return cached;
        }
        string? path = await Client.AssetPictureAsync(item);
        if (!string.IsNullOrEmpty(path) && File.Exists(path))
        {
            _thumbPathCache[item.Id] = path;
            return path;
        }
        return null;
    }

    public int CountForTab(AssetTab tab) => CatalogSummary is not { } s ? 0 : tab switch
    {
        AssetTab.Objects => s.ObjectsCount,
        AssetTab.Materials => s.MaterialsCount,
        AssetTab.Textures => s.TexturesCount,
        AssetTab.Decals => s.DecalsCount,
        _ => 0,
    };
}
