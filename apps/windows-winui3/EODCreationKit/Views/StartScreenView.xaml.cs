using System.ComponentModel;
using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace EODCreationKit.Views;

/// ledger: WF2-START-01
public sealed partial class StartScreenView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly AssetLibraryView _assetLibrary;
    private bool _syncingNav;

    public StartScreenView(StudioAppModel model)
    {
        _model = model;
        InitializeComponent();
        _assetLibrary = new AssetLibraryView(model, null);
        AssetLibraryHost.Content = _assetLibrary;

        SectionNavList.SelectedIndex = 0;
        _model.PropertyChanged += OnModelPropertyChanged;
        RefreshAll();
    }

    private void OnModelPropertyChanged(object? sender, PropertyChangedEventArgs e) =>
        DispatcherQueue.TryEnqueue(RefreshAll);

    private void RefreshAll()
    {
        ReindexBtn.IsEnabled = !_model.IsIndexing;
        InspectorToggleBtn.IsChecked = _model.InspectorPresented;
        InspectorColumn.Width = _model.InspectorPresented ? new GridLength(290) : new GridLength(0);

        if (!string.IsNullOrEmpty(_model.ErrorBanner))
        {
            StatusInfoBar.Severity = InfoBarSeverity.Error;
            StatusInfoBar.Message = _model.ErrorBanner;
            StatusInfoBar.IsOpen = true;
        }
        else if (!string.IsNullOrEmpty(_model.StatusBanner))
        {
            StatusInfoBar.Severity = InfoBarSeverity.Success;
            StatusInfoBar.Message = _model.StatusBanner;
            StatusInfoBar.IsOpen = true;
        }
        else
        {
            StatusInfoBar.IsOpen = false;
        }

        _syncingNav = true;
        SectionNavList.SelectedIndex = _model.SelectedSection switch
        {
            SidebarSection.Home => 0,
            SidebarSection.MyProjects => 1,
            SidebarSection.AssetLibrary => 2,
            _ => 0,
        };
        _syncingNav = false;

        HomeScroll.Visibility = _model.SelectedSection == SidebarSection.Home ? Visibility.Visible : Visibility.Collapsed;
        ProjectsSection.Visibility = _model.SelectedSection == SidebarSection.MyProjects ? Visibility.Visible : Visibility.Collapsed;
        AssetLibraryHost.Visibility = _model.SelectedSection == SidebarSection.AssetLibrary ? Visibility.Visible : Visibility.Collapsed;

        RecentPanel.Visibility = _model.Projects.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        RecentProjectsList.ItemsSource = _model.Projects.Take(6).ToList();

        TemplateCardSubtitle.Text = $"{_model.Templates.Count} retail Eve of Destruction tracks ready to remix";
        TemplatesSection.Visibility = _model.Templates.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        TemplatesCountLabel.Text = $"{_model.Templates.Count} tracks";
        TemplatesGrid.ItemsSource = _model.Templates;

        ProjectsDirLabel.Text = _model.ProjectsDir;
        EmptyProjectsState.Visibility = _model.Projects.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        ProjectsGrid.Visibility = _model.Projects.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        ProjectsGrid.ItemsSource = _model.Projects;

        RefreshRetailCard();
        if (_model.InspectorPresented) RefreshInspector();
    }

    private void RefreshRetailCard()
    {
        if (_model.IsIndexing)
        {
            RetailHeadlineText.Text = "Indexing disc...";
            RetailDetailText.Text = "Scanning retail archives in Rust";
        }
        else if (_model.CatalogSummary is { Indexed: true } s)
        {
            RetailHeadlineText.Text = $"{s.ArchivesScanned} archives indexed";
            RetailDetailText.Text = $"{s.ObjectsCount} objects · {s.TexturesCount} textures";
        }
        else if (_model.RetailStatus is { DiscValid: true } st)
        {
            RetailHeadlineText.Text = $"Disc detected ({st.TrkCount} tracks)";
            RetailDetailText.Text = "Select Re-index disc to build catalog";
        }
        else
        {
            RetailHeadlineText.Text = "Retail disc not linked";
            RetailDetailText.Text = "Install Eve of Destruction or set EOD_DISC_DIR";
        }
    }

    private void RefreshInspector()
    {
        InspectorBody.Children.Clear();
        if (_model.SelectedSection == SidebarSection.AssetLibrary && _model.SelectedAsset is { } asset)
        {
            InspectorBody.Children.Add(MakeSectionCard("Asset",
            [
                ("Name", asset.Name),
                ("Tab", asset.Tab.Title()),
                ("Category", asset.Category),
                ("Detail", asset.Detail),
                ("Archive", asset.ArchiveRel),
                ("Key", asset.Key),
            ]));
        }
        else if (_model.SelectedProject is { } proj)
        {
            InspectorBody.Children.Add(MakeSectionCard("Project",
            [
                ("Name", proj.Name),
                ("Slug", proj.Slug),
                ("Author", proj.Author),
                ("Version", proj.Version),
                ("Tracks", proj.TrackCount.ToString()),
                ("Bundle", proj.BundleDir),
            ]));
        }
        else
        {
            InspectorBody.Children.Add(new TextBlock
            {
                Text = "Select a project or retail asset to inspect its metadata.",
                Foreground = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["TextFillColorSecondaryBrush"],
                TextWrapping = TextWrapping.Wrap,
            });
        }
    }

    private static Border MakeSectionCard(string title, IReadOnlyList<(string Key, string Val)> rows)
    {
        var stack = new StackPanel { Spacing = 8 };
        stack.Children.Add(new TextBlock
        {
            Text = title,
            Style = (Style)Application.Current.Resources["BodyStrongTextBlockStyle"],
        });
        foreach (var (k, v) in rows)
        {
            var g = new Grid();
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(80) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var kl = new TextBlock
            {
                Text = k,
                Foreground = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["TextFillColorSecondaryBrush"],
                Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
            };
            var vl = new TextBlock
            {
                Text = v,
                IsTextSelectionEnabled = true,
                TextWrapping = TextWrapping.Wrap,
                Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
            };
            Grid.SetColumn(vl, 1);
            g.Children.Add(kl);
            g.Children.Add(vl);
            stack.Children.Add(g);
        }
        return new Border
        {
            Padding = new Thickness(12),
            Background = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["CardBackgroundFillColorDefaultBrush"],
            BorderBrush = (Microsoft.UI.Xaml.Media.Brush)Application.Current.Resources["CardStrokeColorDefaultBrush"],
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(4),
            Child = stack,
        };
    }

    private void OnSectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingNav) return;
        _model.SelectedSection = SectionNavList.SelectedIndex switch
        {
            1 => SidebarSection.MyProjects,
            2 => SidebarSection.AssetLibrary,
            _ => SidebarSection.Home,
        };
    }

    private void OnRecentProjectClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is ProjectCardSummary p)
        {
            _model.SelectedProject = p;
            _model.SelectedSection = SidebarSection.MyProjects;
            _model.InspectorPresented = true;
        }
    }

    private void OnTemplateItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is RetailTrackTemplate tpl)
        {
            _model.OpenNewProject(new NewProjectInitialMode.Template(tpl));
        }
    }

    private void OnProjectCardSelected(object sender, SelectionChangedEventArgs e)
    {
        if (ProjectsGrid.SelectedItem is ProjectCardSummary p)
        {
            _model.SelectedProject = p;
            _model.InspectorPresented = true;
        }
    }

    private async void OnOpenProjectClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: ProjectCardSummary p })
        {
            await _model.OpenProjectAsync(p);
        }
    }

    private void OnTrashProjectClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: ProjectCardSummary p })
        {
            _model.ProjectPendingTrash = p;
        }
    }

    private void OnNewBlankProjectClick(object sender, RoutedEventArgs e) =>
        _model.OpenNewProject(new NewProjectInitialMode.Blank());

    private void OnNewTemplateProjectClick(object sender, RoutedEventArgs e) =>
        _model.OpenNewProject(new NewProjectInitialMode.Template(_model.Templates.FirstOrDefault()));

    private async void OnReindexClick(object sender, RoutedEventArgs e) =>
        await _model.ReindexRetailAssetsAsync();

    private void OnToggleInspectorClick(object sender, RoutedEventArgs e) =>
        _model.InspectorPresented = !_model.InspectorPresented;

    private void OnInfoBarClosed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        _model.ErrorBanner = null;
        _model.StatusBanner = null;
    }
}
