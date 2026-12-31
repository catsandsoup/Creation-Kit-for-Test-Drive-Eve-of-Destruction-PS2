using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace EODCreationKit.Views;

/// Full 4x4 affine entity inspector (`Position`, `Rotation°`, `Scale`, `Skew`) + Permanent/Chaos layer controls.
/// ledger: WF2-EDIT-01
public sealed partial class EntityInspectorView : UserControl
{
    private readonly StudioAppModel _model;
    private SceneEntity? _entity;
    private bool _syncing;

    public EntityInspectorView(StudioAppModel model)
    {
        _model = model;
        InitializeComponent();
    }

    public void Bind(SceneEntity entity)
    {
        _syncing = true;
        _entity = entity;
        try
        {
            NameBox.Text = entity.Name;
            TypeValueText.Text = entity.Kind.Label();
            LayerCombo.SelectedIndex = entity.Layer == EntityLayer.Chaos ? 1 : 0;
            VisibleToggle.IsOn = entity.Visible;
            FrozenToggle.IsOn = entity.Frozen;

            var trs = AffineTRS.FromMat4(entity.Transform);
            PosX.Value = Math.Round(trs.PosX, 2);
            PosY.Value = Math.Round(trs.PosY, 2);
            PosZ.Value = Math.Round(trs.PosZ, 2);
            RotX.Value = Math.Round(trs.RotX, 2);
            RotY.Value = Math.Round(trs.RotY, 2);
            RotZ.Value = Math.Round(trs.RotZ, 2);
            ScaleX.Value = Math.Round(trs.ScaleX, 2);
            ScaleY.Value = Math.Round(trs.ScaleY, 2);
            ScaleZ.Value = Math.Round(trs.ScaleZ, 2);
            SkewXY.Value = Math.Round(trs.SkewXY, 2);
            SkewXZ.Value = Math.Round(trs.SkewXZ, 2);
            SkewYZ.Value = Math.Round(trs.SkewYZ, 2);

            bool editable = !entity.Frozen;
            ApplyBtn.IsEnabled = editable;
            ResetBtn.IsEnabled = editable;
            PosX.IsEnabled = PosY.IsEnabled = PosZ.IsEnabled = editable;
            RotX.IsEnabled = RotY.IsEnabled = RotZ.IsEnabled = editable;
            ScaleX.IsEnabled = ScaleY.IsEnabled = ScaleZ.IsEnabled = editable;
            SkewXY.IsEnabled = SkewXZ.IsEnabled = SkewYZ.IsEnabled = editable;

            AssetKeyCard.Visibility = string.IsNullOrEmpty(entity.AssetKey) ? Visibility.Collapsed : Visibility.Visible;
            AssetKeyText.Text = entity.AssetKey ?? string.Empty;
        }
        finally
        {
            _syncing = false;
        }
    }

    private AffineTRS ReadTrs() => new()
    {
        PosX = NumOr(PosX, 0f),
        PosY = NumOr(PosY, 0f),
        PosZ = NumOr(PosZ, 0f),
        RotX = NumOr(RotX, 0f),
        RotY = NumOr(RotY, 0f),
        RotZ = NumOr(RotZ, 0f),
        ScaleX = NumOr(ScaleX, 1f),
        ScaleY = NumOr(ScaleY, 1f),
        ScaleZ = NumOr(ScaleZ, 1f),
        SkewXY = NumOr(SkewXY, 0f),
        SkewXZ = NumOr(SkewXZ, 0f),
        SkewYZ = NumOr(SkewYZ, 0f),
    };

    private static float NumOr(NumberBox box, float fallback) =>
        double.IsNaN(box.Value) || double.IsInfinity(box.Value) ? fallback : (float)box.Value;

    private async void OnNameKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter && _entity is { } ent)
        {
            await _model.UpdateEntityMetaAsync(ent.Id, name: NameBox.Text);
        }
    }

    private async void OnLayerChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncing || _entity is not { } ent) return;
        var next = LayerCombo.SelectedIndex == 1 ? EntityLayer.Chaos : EntityLayer.Permanent;
        await _model.UpdateEntityMetaAsync(ent.Id, layer: next);
    }

    private async void OnVisibleToggled(object sender, RoutedEventArgs e)
    {
        if (_syncing || _entity is not { } ent) return;
        await _model.UpdateEntityMetaAsync(ent.Id, visible: VisibleToggle.IsOn);
    }

    private async void OnFrozenToggled(object sender, RoutedEventArgs e)
    {
        if (_syncing || _entity is not { } ent) return;
        await _model.UpdateEntityMetaAsync(ent.Id, frozen: FrozenToggle.IsOn);
    }

    private async void OnApplyClick(object sender, RoutedEventArgs e)
    {
        if (_entity is { } ent)
        {
            await _model.ApplyTransformAsync(ent.Id, ReadTrs());
        }
    }

    private async void OnResetClick(object sender, RoutedEventArgs e)
    {
        if (_entity is { } ent)
        {
            await _model.ApplyTransformAsync(ent.Id, new AffineTRS());
        }
    }
}
