using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace EODCreationKit.Views;

/// Spline road conformation & Object Placer right-docked panel.
/// ledger: WF2-SPLINE-01
public sealed class SplinePanelView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly StackPanel _root = new() { Spacing = 12, Padding = new Thickness(12) };
    private float _spacing = 6f;
    private float _offset;

    public SplinePanelView(StudioAppModel model)
    {
        _model = model;
        Content = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = _root };
    }

    public void Refresh(PathInfo spline)
    {
        _root.Children.Clear();
        var tools = _model.Tools;

        var closedToggle = new ToggleSwitch { Header = "Closed", IsOn = spline.Closed };
        AutomationProperties.SetAutomationId(closedToggle, "SplineClosedToggle");
        closedToggle.Toggled += async (_, _) =>
            await _model.EditPathAsync(spline.Path, new() { ["edit"] = "set_closed", ["closed"] = closedToggle.IsOn });

        var drawBtn = new Button { Content = tools.Drawing ? "Stop drawing" : "Add points" };
        AutomationProperties.SetAutomationId(drawBtn, "SplineAddPointsBtn");
        drawBtn.Click += (_, _) =>
        {
            tools.Drawing = !tools.Drawing;
            _model.FocusViewportRequested();
            Refresh(spline);
        };

        _root.Children.Add(ToolControls.MakeSectionCard(
            spline.Name,
            ToolControls.MakeLabeledValue("Length", $"{spline.LengthM:F1} m, {spline.Points} points"),
            closedToggle,
            drawBtn));

        var roadToggle = new ToggleSwitch { Header = "Road surface", IsOn = spline.Road };
        AutomationProperties.SetAutomationId(roadToggle, "SplineRoadSurfaceToggle");
        roadToggle.Toggled += async (_, _) => await _model.SetRoadAsync(spline, road: roadToggle.IsOn);

        var groundCombo = new ComboBox { Header = "Ground", HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetAutomationId(groundCombo, "SplineGroundShapeCombo");
        var shapes = Enum.GetValues<RoadShape>();
        foreach (var s in shapes) groundCombo.Items.Add(s.Title());
        var currentShape = spline.Conformation ?? RoadShape.CutAndFill;
        groundCombo.SelectedIndex = Array.IndexOf(shapes, currentShape);
        groundCombo.SelectionChanged += async (_, _) =>
        {
            if (groundCombo.SelectedIndex >= 0 && shapes[groundCombo.SelectedIndex] != currentShape)
            {
                await _model.SetRoadAsync(spline, shape: shapes[groundCombo.SelectedIndex]);
            }
        };

        var fitBtn = new Button
        {
            Content = "Fit ground to road",
            IsEnabled = currentShape != RoadShape.Bridge && spline.Points >= 2,
        };
        AutomationProperties.SetAutomationId(fitBtn, "SplineFitGroundBtn");
        fitBtn.Click += async (_, _) =>
            await _model.RunOnGroundAsync("fit_ground", new() { ["spline_id"] = spline.Path.Id ?? 0UL });

        var roadChildren = new List<UIElement>
        {
            roadToggle,
            ToolControls.MakeValueSlider(
                "SplineWidthSlider", "Width", spline.WidthM, 0.5f, 60f, "{0:F1} m",
                done: w => _ = _model.EditPathAsync(spline.Path, new() { ["edit"] = "set_width", ["width_m"] = w })),
        };
        if (spline.Road) roadChildren.Add(ToolControls.MakeMaterialRow(_model, spline.MaterialKey));
        roadChildren.Add(groundCombo);
        roadChildren.Add(fitBtn);
        _root.Children.Add(ToolControls.MakeSectionCard("Road", roadChildren.ToArray()));

        var placerChildren = new List<UIElement>
        {
            ToolControls.MakeValueSlider("SplinePlacerSpacingSlider", "Spacing", _spacing, 0.5f, 50f, "{0:F1} m", v => _spacing = v),
            ToolControls.MakeValueSlider("SplinePlacerOffsetSlider", "Side offset", _offset, -40f, 40f, "{0:F1} m", v => _offset = v),
        };
        if (_model.SelectedAsset is { Tab: AssetTab.Objects } asset)
        {
            var placeBtn = new Button
            {
                Content = $"Place {asset.Name} along the spline",
                IsEnabled = spline.Points >= 2,
            };
            AutomationProperties.SetAutomationId(placeBtn, "SplinePlaceObjectsBtn");
            placeBtn.Click += async (_, _) => await _model.RunOnGroundAsync("place_along", new()
            {
                ["spline_id"] = spline.Path.Id ?? 0UL,
                ["asset_key"] = asset.Key,
                ["spacing_m"] = _spacing,
                ["lateral_offset_m"] = _offset,
                ["layer"] = _model.PlacementLayer.WireValue(),
            });
            placerChildren.Add(placeBtn);
        }
        else
        {
            placerChildren.Add(new TextBlock
            {
                Text = "Choose an object in the Asset Library to place it along this spline.",
                Foreground = ToolControls.ThemeBrush("TextFillColorSecondaryBrush"),
                Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
                TextWrapping = TextWrapping.Wrap,
            });
        }
        _root.Children.Add(ToolControls.MakeSectionCard("Object placer", placerChildren.ToArray()));

        var delBtn = new Button { Content = "Delete spline" };
        AutomationProperties.SetAutomationId(delBtn, "SplineDeleteBtn");
        delBtn.Click += async (_, _) => await _model.DeletePathAsync(spline.Path);
        _root.Children.Add(ToolControls.MakeSectionCard(string.Empty, delBtn));
    }
}
