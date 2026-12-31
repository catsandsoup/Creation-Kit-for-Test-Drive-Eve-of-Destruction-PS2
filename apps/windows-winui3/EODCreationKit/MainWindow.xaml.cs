using System.ComponentModel;
using System.Runtime.InteropServices;
using EODCreationKit.State;
using EODCreationKit.Views;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.System;
using Windows.UI.Core;

namespace EODCreationKit;

internal sealed class WinUiDispatcher : IUiDispatcher
{
    private readonly DispatcherQueue _queue;
    public WinUiDispatcher(DispatcherQueue queue) => _queue = queue;

    public void Post(Action action)
    {
        if (_queue.HasThreadAccess) action();
        else _queue.TryEnqueue(() => action());
    }
}

/// Primary studio window with Mica backdrop, DPI-scaled sizing, MenuBar accelerators, and dialog coordination.
/// ledger: WF2-START-01
public sealed partial class MainWindow : Window
{
    [DllImport("user32.dll", ExactSpelling = true)]
    private static extern uint GetDpiForWindow(IntPtr hWnd);

    private readonly StartScreenView _startScreen;
    private TrackEditorView? _trackEditor;
    private bool _dialogOpen;

    public StudioAppModel Model { get; }
    public IntPtr WindowHandle { get; }

    public MainWindow()
    {
        InitializeComponent();
        SystemBackdrop = new MicaBackdrop();

        WindowHandle = WinRT.Interop.WindowNative.GetWindowHandle(this);
        var winId = Win32Interop.GetWindowIdFromWindow(WindowHandle);
        var appWin = AppWindow.GetFromWindowId(winId);
        uint dpi = GetDpiForWindow(WindowHandle);
        double scale = (dpi > 0 ? dpi : 96u) / 96.0;
        appWin.Resize(new SizeInt32((int)Math.Round(1380 * scale), (int)Math.Round(860 * scale)));

        Model = new StudioAppModel(new WinUiDispatcher(DispatcherQueue));
        _startScreen = new StartScreenView(Model);
        ShellHost.Content = _startScreen;

        Model.PropertyChanged += OnModelPropertyChanged;
        Closed += OnWindowClosed;
        RootGrid.Loaded += async (_, _) =>
        {
            UpdateMenuEnablement();
            await Model.BootstrapAsync();
        };
    }

    public bool IsModalDialogOpen => _dialogOpen;

    public bool IsTextInputFocused()
    {
        if (RootGrid.XamlRoot is null) return false;
        object? focused = FocusManager.GetFocusedElement(RootGrid.XamlRoot);
        return focused is TextBox or NumberBox or AutoSuggestBox or PasswordBox or RichEditBox;
    }

    private void OnWindowClosed(object sender, WindowEventArgs args)
    {
        Model.PropertyChanged -= OnModelPropertyChanged;
        Model.Dispose();
    }

    private void OnModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            if (e.PropertyName is nameof(StudioAppModel.ActiveScene))
            {
                SyncShellView();
            }
            if (e.PropertyName is nameof(StudioAppModel.ShowNewProjectDialog) && Model.ShowNewProjectDialog)
            {
                Model.ShowNewProjectDialog = false;
                _ = ShowNewProjectDialogAsync();
            }
            if (e.PropertyName is nameof(StudioAppModel.ProjectPendingTrash) && Model.ProjectPendingTrash is { } proj)
            {
                _ = ShowTrashConfirmationAsync(proj);
            }
            UpdateMenuEnablement();
        });
    }

    private void SyncShellView()
    {
        if (Model.ActiveScene is not null)
        {
            _trackEditor ??= new TrackEditorView(Model, this);
            _trackEditor.RefreshFromScene();
            if (!ReferenceEquals(ShellHost.Content, _trackEditor))
            {
                ShellHost.Content = _trackEditor;
            }
            Title = $"{Model.ActiveScene.ProjectName} — {Model.ActiveScene.ActiveTrackId} — EOD Creation Kit";
        }
        else
        {
            _trackEditor = null;
            if (!ReferenceEquals(ShellHost.Content, _startScreen))
            {
                ShellHost.Content = _startScreen;
            }
            Title = "EOD Creation Kit";
        }
    }

    private void UpdateMenuEnablement()
    {
        bool editing = Model.IsEditingTrack;
        bool hasSel = Model.SelectedEntityId.HasValue;
        bool connected = Model.LiveStatus?.Connected == true;
        bool running = Model.LiveStatus?.ProcessRunning == true;

        MenuSaveMode.IsEnabled = editing;
        MenuSaveAll.IsEnabled = editing;
        MenuDuplicate.IsEnabled = hasSel;
        MenuDelete.IsEnabled = hasSel;
        MenuStartGame.IsEnabled = editing;
        MenuToggleDrive.IsEnabled = connected;
        MenuRestartGame.IsEnabled = editing;
        MenuStopGame.IsEnabled = running;
    }

    private void OnRootKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (_trackEditor is null || _dialogOpen) return;
        var mods = CurrentModifiers();
        if (_trackEditor.InputController.TakesKeyFromElsewhere((ushort)e.Key, mods))
        {
            e.Handled = true;
        }
    }

    internal static ViewportModifiers CurrentModifiers()
    {
        var mods = ViewportModifiers.None;
        if (Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift).HasFlag(CoreVirtualKeyStates.Down))
            mods |= ViewportModifiers.Shift;
        if (Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control).HasFlag(CoreVirtualKeyStates.Down))
            mods |= ViewportModifiers.Control;
        if (Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Menu).HasFlag(CoreVirtualKeyStates.Down))
            mods |= ViewportModifiers.Alt;
        if (Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.LeftWindows).HasFlag(CoreVirtualKeyStates.Down))
            mods |= ViewportModifiers.Command;
        return mods;
    }

    private async Task ShowNewProjectDialogAsync()
    {
        if (_dialogOpen || RootGrid.XamlRoot is null) return;
        _dialogOpen = true;
        try
        {
            var dlg = new NewProjectDialog(Model, Model.NewProjectMode) { XamlRoot = RootGrid.XamlRoot };
            await dlg.ShowAsync();
        }
        finally
        {
            _dialogOpen = false;
        }
    }

    private async Task ShowTrashConfirmationAsync(Bridge.ProjectCardSummary project)
    {
        if (_dialogOpen || RootGrid.XamlRoot is null) return;
        _dialogOpen = true;
        try
        {
            var dlg = new ContentDialog
            {
                XamlRoot = RootGrid.XamlRoot,
                Title = "Move project to Trash?",
                Content = $"Move \"{project.Name}\" ({project.BundleDir}) to Trash? You can restore it from Trash later.",
                PrimaryButtonText = "Move to Trash",
                CloseButtonText = "Cancel",
                DefaultButton = ContentDialogButton.Close,
            };
            var res = await dlg.ShowAsync();
            if (res == ContentDialogResult.Primary)
            {
                await Model.ConfirmTrashAsync(project);
            }
            else
            {
                Model.ProjectPendingTrash = null;
            }
        }
        finally
        {
            _dialogOpen = false;
        }
    }

    private async void OnSettingsClick(object sender, RoutedEventArgs e)
    {
        if (_dialogOpen || RootGrid.XamlRoot is null) return;
        _dialogOpen = true;
        try
        {
            var dlg = new ContentDialog
            {
                XamlRoot = RootGrid.XamlRoot,
                Title = "Settings and privacy",
                Content = new SettingsConsentView(),
                CloseButtonText = "Close",
                DefaultButton = ContentDialogButton.Close,
            };
            await dlg.ShowAsync();
        }
        finally
        {
            _dialogOpen = false;
        }
    }

    private void OnNewBlankProjectClick(object sender, RoutedEventArgs e) =>
        Model.OpenNewProject(new NewProjectInitialMode.Blank());

    private void OnNewTemplateProjectClick(object sender, RoutedEventArgs e) =>
        Model.OpenNewProject(new NewProjectInitialMode.Template(Model.Templates.FirstOrDefault()));

    private async void OnSaveCurrentModeClick(object sender, RoutedEventArgs e) => await Model.SaveCurrentModeAsync();
    private async void OnSaveAllClick(object sender, RoutedEventArgs e) => await Model.SaveAllAsync();
    private async void OnUndoClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.PerformAsync(StudioAppModel.EditAction.Undo); }
    private async void OnRedoClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.PerformAsync(StudioAppModel.EditAction.Redo); }
    private async void OnCutClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.PerformAsync(StudioAppModel.EditAction.Cut); }
    private async void OnCopyClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.PerformAsync(StudioAppModel.EditAction.Copy); }
    private async void OnPasteClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.PerformAsync(StudioAppModel.EditAction.Paste); }
    private async void OnDuplicateClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.PerformAsync(StudioAppModel.EditAction.Duplicate); }
    private async void OnDeleteClick(object sender, RoutedEventArgs e) { if (!IsTextInputFocused()) await Model.DeleteSelectedAsync(); }
    private void OnToggleInspectorClick(object sender, RoutedEventArgs e) => Model.InspectorPresented = !Model.InspectorPresented;
    private async void OnStartGameClick(object sender, RoutedEventArgs e) => await Model.ConnectOrLaunchLiveEodAsync();
    private async void OnToggleDriveClick(object sender, RoutedEventArgs e) => await Model.ToggleF4DriveModeAsync();
    private async void OnRestartGameClick(object sender, RoutedEventArgs e) => await Model.RelaunchAndResyncLiveEodAsync();
    private async void OnStopGameClick(object sender, RoutedEventArgs e) => await Model.StopLiveEodAsync();
}
