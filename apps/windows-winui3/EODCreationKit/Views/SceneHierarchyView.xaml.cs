using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace EODCreationKit.Views;

/// Track scene hierarchy list synchronized two-ways with the 3D Scene View.
/// ledger: WF2-EDIT-01
public sealed partial class SceneHierarchyView : UserControl
{
    private readonly StudioAppModel _model;
    private bool _syncing;

    public SceneHierarchyView(StudioAppModel model)
    {
        _model = model;
        InitializeComponent();
    }

    public static Visibility BoolToVis(bool v) => v ? Visibility.Visible : Visibility.Collapsed;

    public void Refresh(ActiveSceneSnapshot scene)
    {
        _syncing = true;
        try
        {
            PermanentLayerBtn.IsChecked = _model.PlacementLayer == EntityLayer.Permanent;
            ChaosLayerBtn.IsChecked = _model.PlacementLayer == EntityLayer.Chaos;

            var splines = _model.Paths(PathKind.Spline);
            SplinesSection.Visibility = splines.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            SplinesHeaderText.Text = $"Splines ({splines.Count})";
            SplinesStack.Children.Clear();
            foreach (var sp in splines)
            {
                SplinesStack.Children.Add(ToolControls.MakePathRow(_model, sp, "\uEE56"));
            }

            EntitiesHeaderText.Text = $"Entities ({scene.Entities.Count})";
            EmptyEntitiesHint.Visibility = scene.Entities.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            EntitiesList.Visibility = scene.Entities.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            EntitiesList.ItemsSource = scene.Entities;

            if (_model.SelectedEntityId is ulong selId)
            {
                var match = scene.Entities.FirstOrDefault(e => e.Id == selId);
                EntitiesList.SelectedItem = match;
                if (match is not null) EntitiesList.ScrollIntoView(match);
            }
            else
            {
                EntitiesList.SelectedItem = null;
            }
        }
        finally
        {
            _syncing = false;
        }
    }

    private void OnPermanentLayerClick(object sender, RoutedEventArgs e)
    {
        _model.PlacementLayer = EntityLayer.Permanent;
        PermanentLayerBtn.IsChecked = true;
        ChaosLayerBtn.IsChecked = false;
    }

    private void OnChaosLayerClick(object sender, RoutedEventArgs e)
    {
        _model.PlacementLayer = EntityLayer.Chaos;
        PermanentLayerBtn.IsChecked = false;
        ChaosLayerBtn.IsChecked = true;
    }

    private void OnEntitySelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncing) return;
        _model.SelectedEntityId = (EntitiesList.SelectedItem as SceneEntity)?.Id;
    }

    private async void OnToggleVisibleClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: SceneEntity entity })
        {
            await _model.UpdateEntityMetaAsync(entity.Id, visible: !entity.Visible);
        }
    }

    private async void OnToggleFrozenClick(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: SceneEntity entity })
        {
            await _model.UpdateEntityMetaAsync(entity.Id, frozen: !entity.Frozen);
        }
    }

    private void OnEntityRowRightTapped(object sender, RightTappedRoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: SceneEntity entity } target) return;
        var menu = new MenuFlyout();

        var dup = new MenuFlyoutItem { Text = "Duplicate" };
        dup.Click += async (_, _) => await _model.DuplicateEntityAsync(entity.Id);
        menu.Items.Add(dup);

        var frz = new MenuFlyoutItem { Text = entity.Frozen ? "Unfreeze" : "Freeze" };
        frz.Click += async (_, _) => await _model.UpdateEntityMetaAsync(entity.Id, frozen: !entity.Frozen);
        menu.Items.Add(frz);

        var vis = new MenuFlyoutItem { Text = entity.Visible ? "Hide" : "Show" };
        vis.Click += async (_, _) => await _model.UpdateEntityMetaAsync(entity.Id, visible: !entity.Visible);
        menu.Items.Add(vis);

        menu.Items.Add(new MenuFlyoutSeparator());

        if (entity.Layer == EntityLayer.Chaos)
        {
            var toPerm = new MenuFlyoutItem { Text = "Freeze Chaos into Permanent Track" };
            toPerm.Click += async (_, _) => await _model.UpdateEntityMetaAsync(entity.Id, layer: EntityLayer.Permanent);
            menu.Items.Add(toPerm);
        }
        else
        {
            var toChaos = new MenuFlyoutItem { Text = "Move to Chaos Layer" };
            toChaos.Click += async (_, _) => await _model.UpdateEntityMetaAsync(entity.Id, layer: EntityLayer.Chaos);
            menu.Items.Add(toChaos);
        }

        menu.Items.Add(new MenuFlyoutSeparator());
        var del = new MenuFlyoutItem { Text = "Delete", IsEnabled = !entity.Frozen };
        del.Click += async (_, _) => await _model.DeleteEntityAsync(entity.Id);
        menu.Items.Add(del);

        menu.ShowAt(target, e.GetPosition(target));
    }

    private async void OnAddTrackBarrierClick(object sender, RoutedEventArgs e) =>
        await _model.SpawnBarrierAsync(EntityKind.InvisibleTrackBarrier);

    private async void OnAddHeightBarrierClick(object sender, RoutedEventArgs e) =>
        await _model.SpawnBarrierAsync(EntityKind.InvisibleHeightBarrier);

    private async void OnCreateSplineClick(object sender, RoutedEventArgs e)
    {
        if (_model.ActiveScene is { Mode: not TrackEditMode.SceneEdit })
        {
            await _model.SetTrackEditModeAsync(TrackEditMode.SceneEdit);
        }
        _model.StartLine(EditTools.NewLineKind.Spline);
    }
}
