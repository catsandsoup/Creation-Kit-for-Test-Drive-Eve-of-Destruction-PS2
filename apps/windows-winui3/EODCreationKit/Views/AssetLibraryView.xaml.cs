using System.ComponentModel;
using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Core;

namespace EODCreationKit.Views;

/// Virtualized Universal EOD Asset Library with Rust-backed search, thumbnails, and viewport drag ghost.
/// ledger: EOD-RETAIL-01
public sealed partial class AssetLibraryView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly Action<AssetSearchItem>? _onPlaceObject;
    private bool _syncing;
    private AssetSearchItem? _pressCandidate;
    private Point _pressOrigin;
    private bool _draggingItem;

    public AssetLibraryView(StudioAppModel model, Action<AssetSearchItem>? onPlaceObject)
    {
        _model = model;
        _onPlaceObject = onPlaceObject;
        InitializeComponent();
        _model.PropertyChanged += OnModelPropertyChanged;
        RefreshUi();
    }

    private void OnModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(StudioAppModel.CatalogSummary) or
            nameof(StudioAppModel.ActiveTab) or
            nameof(StudioAppModel.SelectedCategory) or
            nameof(StudioAppModel.AssetResult) or
            nameof(StudioAppModel.IsIndexing))
        {
            DispatcherQueue.TryEnqueue(RefreshUi);
        }
    }

    private void RefreshUi()
    {
        _syncing = true;
        try
        {
            TabObjectsBtn.Content = $"Objects ({_model.CountForTab(AssetTab.Objects)})";
            TabMaterialsBtn.Content = $"Materials ({_model.CountForTab(AssetTab.Materials)})";
            TabTexturesBtn.Content = $"Textures ({_model.CountForTab(AssetTab.Textures)})";
            TabDecalsBtn.Content = $"Decals ({_model.CountForTab(AssetTab.Decals)})";

            TabObjectsBtn.IsChecked = _model.ActiveTab == AssetTab.Objects;
            TabMaterialsBtn.IsChecked = _model.ActiveTab == AssetTab.Materials;
            TabTexturesBtn.IsChecked = _model.ActiveTab == AssetTab.Textures;
            TabDecalsBtn.IsChecked = _model.ActiveTab == AssetTab.Decals;

            var cats = _model.CatalogSummary?.ObjectCategories ?? [];
            bool showCats = _model.ActiveTab == AssetTab.Objects && cats.Count > 0;
            CategoryCombo.Visibility = showCats ? Visibility.Visible : Visibility.Collapsed;
            if (showCats && CategoryCombo.Items.Count != cats.Count + 1)
            {
                CategoryCombo.Items.Clear();
                CategoryCombo.Items.Add("All categories");
                foreach (string c in cats) CategoryCombo.Items.Add(c);
            }
            if (showCats)
            {
                CategoryCombo.SelectedIndex = string.IsNullOrEmpty(_model.SelectedCategory)
                    ? 0
                    : Math.Max(0, cats.IndexOf(_model.SelectedCategory) + 1);
            }

            if (_model.AssetResult is { } res)
            {
                MatchCounterText.Text = $"{res.MatchedCount} / {res.TotalInTab}";
                AssetsGrid.ItemsSource = res.Items;
                bool hasItems = res.Items.Count > 0;
                AssetsGrid.Visibility = hasItems ? Visibility.Visible : Visibility.Collapsed;
                EmptyStatePanel.Visibility = hasItems ? Visibility.Collapsed : Visibility.Visible;
                if (!hasItems)
                {
                    EmptyHeadline.Text = _model.IsIndexing ? "Indexing retail disc..." : "No matching assets";
                    EmptySubtitle.Text = _model.IsIndexing
                        ? "Scanning all retail tracks, vehicles, skies, and textures in Rust."
                        : "Try clearing the search query or switching category tabs.";
                }
            }
            else
            {
                MatchCounterText.Text = string.Empty;
                AssetsGrid.Visibility = Visibility.Collapsed;
                EmptyStatePanel.Visibility = Visibility.Visible;
                EmptyHeadline.Text = _model.IsIndexing ? "Indexing retail disc..." : "No matching assets";
                EmptySubtitle.Text = "Retail assets appear here once indexed.";
            }
        }
        finally
        {
            _syncing = false;
        }
    }

    private async void OnTabButtonClick(object sender, RoutedEventArgs e)
    {
        if (_syncing) return;
        AssetTab next = ReferenceEquals(sender, TabMaterialsBtn) ? AssetTab.Materials
            : ReferenceEquals(sender, TabTexturesBtn) ? AssetTab.Textures
            : ReferenceEquals(sender, TabDecalsBtn) ? AssetTab.Decals
            : AssetTab.Objects;
        _model.ActiveTab = next;
        RefreshUi();
        await _model.RefreshAssetsNowAsync();
    }

    private async void OnCategoryChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncing) return;
        _model.SelectedCategory = CategoryCombo.SelectedIndex <= 0
            ? null
            : CategoryCombo.SelectedItem as string;
        await _model.RefreshAssetsNowAsync();
    }

    private void OnSearchTextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (_syncing) return;
        _model.AssetSearchText = sender.Text;
        _model.ScheduleAssetSearch();
    }

    private void OnAssetSelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (AssetsGrid.SelectedItem is AssetSearchItem item)
        {
            _model.SelectedAsset = item;
            if (!_model.IsEditingTrack) _model.InspectorPresented = true;
        }
    }

    private void OnPlaceButtonClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: AssetSearchItem item })
        {
            if (_onPlaceObject is not null && item.Tab == AssetTab.Objects)
            {
                _onPlaceObject(item);
            }
            else if (item.Key.StartsWith("tex/", StringComparison.Ordinal))
            {
                _ = _model.SetMaterialAsync(item);
            }
        }
    }

    private async void OnContainerContentChanging(ListViewBase sender, ContainerContentChangingEventArgs args)
    {
        if (args.InRecycleQueue || args.Item is not AssetSearchItem item) return;
        if (args.ItemContainer.ContentTemplateRoot is not Border root) return;
        if (root.FindName("ThumbImage") is not Image img) return;
        img.Source = null;

        string? pngPath = await _model.LoadThumbnailPathAsync(item);
        if (string.IsNullOrEmpty(pngPath) || !Equals(args.Item, item)) return;
        try
        {
            img.Source = new BitmapImage(new Uri(pngPath));
        }
        catch { }
    }

    private void OnCardPointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_model.IsEditingTrack || sender is not FrameworkElement { DataContext: AssetSearchItem item }) return;
        if (item.Tab != AssetTab.Objects && !item.Key.StartsWith("tex/", StringComparison.Ordinal)) return;
        _pressCandidate = item;
        _pressOrigin = e.GetCurrentPoint(this).Position;
        _draggingItem = false;
    }

    private void OnCardPointerMoved(object sender, PointerRoutedEventArgs e)
    {
        if (_pressCandidate is not { } item || sender is not UIElement el) return;
        var pt = e.GetCurrentPoint(this);
        if (!pt.Properties.IsLeftButtonPressed) return;
        double dx = pt.Position.X - _pressOrigin.X;
        double dy = pt.Position.Y - _pressOrigin.Y;
        if (!_draggingItem && Math.Sqrt(dx * dx + dy * dy) >= 6.0)
        {
            _draggingItem = true;
            el.CapturePointer(e.Pointer);
        }
        if (_draggingItem)
        {
            _model.DragFromLibrary(item);
        }
    }

    private void OnCardPointerReleased(object sender, PointerRoutedEventArgs e)
    {
        if (sender is UIElement el) el.ReleasePointerCaptures();
        if (_draggingItem)
        {
            bool ctrl = Microsoft.UI.Input.InputKeyboardSource
                .GetKeyStateForCurrentThread(VirtualKey.Control)
                .HasFlag(CoreVirtualKeyStates.Down);
            _model.DropFromLibrary(alignToNormal: ctrl);
        }
        _pressCandidate = null;
        _draggingItem = false;
    }
}
