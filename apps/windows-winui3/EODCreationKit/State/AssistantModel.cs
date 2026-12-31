using EODCreationKit.Bridge;

namespace EODCreationKit.State;

/// The assistant chat beside the picture.
/// ledger: PLAT-AGENT-01
public sealed class AssistantModel : ObservableBase
{
    public static readonly IReadOnlyList<string> Starters =
    [
        "Line the outside of every sharp corner with tires",
        "Build a jump on the longest straight",
        "Check the race route and fix what is wrong",
        "Bring in the map I drop here, with its textures and racing line",
    ];

    private readonly AssistantLink _link;
    private List<ChatItem> _items = [];
    private List<AssistantApp> _apps = [];
    private bool _busy;
    private ulong _undoable;
    private string _draft = string.Empty;
    private List<string> _files = [];
    private string? _note;
    private bool _noteIsProblem;
    private bool _paneShown;
    private AssistantProvider _provider = AssistantProvider.ClaudeCode;
    private ulong? _version;
    private ulong _lastEdit;
    private CancellationTokenSource? _watchingCts;

    public Func<Task> TrackChanged { get; set; } = static () => Task.CompletedTask;

    public AssistantModel(StudioClient client)
    {
        _link = new AssistantLink(client);
    }

    public IReadOnlyList<ChatItem> Items => _items;
    public IReadOnlyList<AssistantApp> Apps => _apps;
    public IReadOnlyList<AssistantApp> ChatApps => _apps.Where(a => a.ChatsHere).ToList();
    public bool Busy { get => _busy; private set { if (SetProperty(ref _busy, value)) OnPropertyChanged(nameof(CanSend)); } }
    public ulong Undoable { get => _undoable; private set => SetProperty(ref _undoable, value); }
    public string Draft { get => _draft; set { if (SetProperty(ref _draft, value)) OnPropertyChanged(nameof(CanSend)); } }
    public IReadOnlyList<string> Files => _files;
    public string? Note { get => _note; private set => SetProperty(ref _note, value); }
    public bool NoteIsProblem { get => _noteIsProblem; private set => SetProperty(ref _noteIsProblem, value); }
    public bool PaneShown { get => _paneShown; set => SetProperty(ref _paneShown, value); }
    public AssistantProvider Provider { get => _provider; set { if (SetProperty(ref _provider, value)) OnPropertyChanged(nameof(CanSend)); } }

    public bool CanSend =>
        !_busy &&
        !string.IsNullOrWhiteSpace(_draft) &&
        ChatApps.Any(a => a.Provider == _provider);

    public void Start()
    {
        _watchingCts?.Cancel();
        var cts = new CancellationTokenSource();
        _watchingCts = cts;
        _ = WatchLoopAsync(cts.Token);
    }

    private async Task WatchLoopAsync(CancellationToken ct)
    {
        await RunActionAsync("listen");
        if (!ChatApps.Any(a => a.Provider == _provider) && ChatApps.Count > 0)
        {
            Provider = ChatApps[0].Provider;
        }
        while (!ct.IsCancellationRequested)
        {
            await PollAsync();
            try
            {
                await Task.Delay(_busy ? 150 : 800, ct);
            }
            catch (OperationCanceledException)
            {
                return;
            }
        }
    }

    public void Leave()
    {
        _watchingCts?.Cancel();
        _watchingCts = null;
        if (_busy)
        {
            _ = StopAsync();
        }
    }

    private async Task PollAsync()
    {
        try
        {
            var status = await _link.RunAsync("status", new() { ["seen"] = _version ?? 0UL });
            await TakeAsync(status);
        }
        catch
        {
            // Transient poll failure ignored.
        }
    }

    public async Task TakeAsync(AssistantStatus status)
    {
        Busy = status.Busy;
        Undoable = status.Undoable;
        _version = status.Version;
        if (status.Providers is not null)
        {
            _apps = status.Providers;
            OnPropertyChanged(nameof(Apps));
            OnPropertyChanged(nameof(ChatApps));
            OnPropertyChanged(nameof(CanSend));
        }
        if (status.Message is not null)
        {
            Note = status.Message;
            NoteIsProblem = false;
        }
        if (status.Items is null || _items.SequenceEqual(status.Items))
        {
            return;
        }
        _items = status.Items;
        OnPropertyChanged(nameof(Items));

        ulong edit = _items.LastOrDefault(i => i.Who is ChatWho.Action or ChatWho.FailedAction)?.Id ?? 0UL;
        if (edit != _lastEdit)
        {
            _lastEdit = edit;
            await TrackChanged();
        }
    }

    private async Task RunActionAsync(string action, Dictionary<string, object?>? fields = null)
    {
        Note = null;
        try
        {
            var status = await _link.RunAsync(action, fields);
            await TakeAsync(status);
        }
        catch (Exception ex)
        {
            Note = ex.Message;
            NoteIsProblem = true;
        }
    }

    public async Task SendAsync(ulong? selected)
    {
        if (!CanSend) return;
        var fields = new Dictionary<string, object?>
        {
            ["provider"] = _provider.WireValue(),
            ["text"] = _draft,
            ["files"] = _files.ToArray(),
            ["selected"] = selected,
        };
        await RunActionAsync("send", fields);
        if (!NoteIsProblem || Note is null)
        {
            Draft = string.Empty;
            _files = [];
            OnPropertyChanged(nameof(Files));
        }
    }

    public Task StopAsync() => RunActionAsync("stop");
    public Task UndoChangesAsync() => RunActionAsync("undo_changes");
    public Task ClearAsync() => RunActionAsync("clear");
    public Task ConnectAsync(AssistantProvider app) =>
        RunActionAsync("connect", new() { ["provider"] = app.WireValue() });

    public void Give(IEnumerable<string> filePaths)
    {
        bool changed = false;
        foreach (string raw in filePaths)
        {
            if (string.IsNullOrWhiteSpace(raw)) continue;
            string full = Path.GetFullPath(raw);
            if (!_files.Contains(full, StringComparer.OrdinalIgnoreCase))
            {
                _files.Add(full);
                changed = true;
            }
        }
        if (changed)
        {
            OnPropertyChanged(nameof(Files));
        }
    }

    public void RemoveFile(string path)
    {
        if (_files.RemoveAll(f => string.Equals(f, path, StringComparison.OrdinalIgnoreCase)) > 0)
        {
            OnPropertyChanged(nameof(Files));
        }
    }
}
