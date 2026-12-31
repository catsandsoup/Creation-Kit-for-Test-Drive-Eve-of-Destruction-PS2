using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace EODCreationKit.Views;

/// Terrain Paint & Sculpt right-docked panel mirroring WF2 `tutorial_blend_paint_panel.jpg`.
/// ledger: WF2-TERRAIN-01
public sealed class TerrainPaintPanelView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly StackPanel _root = new() { Spacing = 12, Padding = new Thickness(12) };

    public TerrainPaintPanelView(StudioAppModel model)
    {
        _model = model;
        Content = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = _root };
    }

    public void Refresh(TerrainSummary terrain)
    {
        _root.Children.Clear();
        var tools = _model.Tools;

        var toolCombo = new ComboBox
        {
            Header = "Tool",
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        AutomationProperties.SetAutomationId(toolCombo, "TerrainToolCombo");
        var allGround = Enum.GetValues<EditTools.GroundKind>();
        foreach (var g in allGround)
        {
            toolCombo.Items.Add(EditTools.GroundTitle(g));
        }
        toolCombo.SelectedIndex = Array.IndexOf(allGround, tools.Ground);
        toolCombo.SelectionChanged += (_, _) =>
        {
            if (toolCombo.SelectedIndex >= 0)
            {
                tools.Ground = allGround[toolCombo.SelectedIndex];
                Refresh(terrain);
            }
        };
        _root.Children.Add(ToolControls.MakeSectionCard("Tool", toolCombo));

        if (tools.Ground == EditTools.GroundKind.Paint)
        {
            var brushCombo = new ComboBox { Header = "Brush type", HorizontalAlignment = HorizontalAlignment.Stretch };
            AutomationProperties.SetAutomationId(brushCombo, "TerrainBrushTypeCombo");
            string[] kinds = ["circle", "bitmap", "smooth"];
            string[] titles = ["Circle", "Bitmap", "Smooth"];
            for (int i = 0; i < titles.Length; i++) brushCombo.Items.Add(titles[i]);
            brushCombo.SelectedIndex = Math.Max(0, Array.IndexOf(kinds, tools.PaintBrush));
            brushCombo.SelectionChanged += (_, _) =>
            {
                if (brushCombo.SelectedIndex >= 0)
                {
                    tools.PaintBrush = kinds[brushCombo.SelectedIndex];
                    Refresh(terrain);
                }
            };

            var items = new List<UIElement>
            {
                brushCombo,
                ToolControls.MakeValueSlider("TerrainPaintSizeSlider", "Size", tools.PaintSize, 0.5f, 80f, "{0:F1} m", v => tools.PaintSize = v),
                ToolControls.MakeValueSlider("TerrainPaintOpacitySlider", "Opacity", tools.PaintOpacity, 0.05f, 1f, "{0:F2}", v => tools.PaintOpacity = v),
                ToolControls.MakeValueSlider("TerrainPaintFalloffSlider", "Falloff", tools.PaintFalloff, 0f, 1f, "{0:F2}", v => tools.PaintFalloff = v),
            };
            if (tools.PaintBrush == "smooth")
            {
                var smoothBox = new NumberBox
                {
                    Header = "Smooth size",
                    Minimum = 1,
                    Maximum = 8,
                    SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
                    Value = tools.SmoothSize,
                };
                AutomationProperties.SetAutomationId(smoothBox, "TerrainSmoothSizeBox");
                smoothBox.ValueChanged += (_, a) => { if (!double.IsNaN(a.NewValue)) tools.SmoothSize = (int)a.NewValue; };
                items.Add(smoothBox);
            }
            _root.Children.Add(ToolControls.MakeSectionCard("Brush settings", items.ToArray()));
        }
        else
        {
            var items = new List<UIElement>
            {
                ToolControls.MakeValueSlider(
                    "TerrainSculptSizeSlider",
                    tools.Ground == EditTools.GroundKind.Ramp ? "Half width" : "Size",
                    tools.SculptSize, 0.5f, 80f, "{0:F1} m", v => tools.SculptSize = v),
            };
            if (tools.Ground is EditTools.GroundKind.Raise or EditTools.GroundKind.Lower)
            {
                items.Add(ToolControls.MakeValueSlider("TerrainSculptSpeedSlider", "Speed", tools.SculptSpeed, 0.2f, 30f, "{0:F1} m/s", v => tools.SculptSpeed = v));
            }
            else if (tools.Ground is EditTools.GroundKind.Smooth or EditTools.GroundKind.Flatten)
            {
                items.Add(ToolControls.MakeValueSlider("TerrainSculptStrengthSlider", "Strength", tools.SculptStrength, 0.05f, 1f, "{0:F2}", v => tools.SculptStrength = v));
            }
            if (tools.Ground is not EditTools.GroundKind.Hole and not EditTools.GroundKind.Fill)
            {
                items.Add(ToolControls.MakeValueSlider("TerrainSculptFalloffSlider", "Falloff", tools.SculptFalloff, 0f, 1f, "{0:F2}", v => tools.SculptFalloff = v));
            }
            _root.Children.Add(ToolControls.MakeSectionCard("Brush settings", items.ToArray()));
        }

        var layerStack = new StackPanel { Spacing = 4 };
        for (int i = 0; i < terrain.Layers.Count; i++)
        {
            int idx = i;
            var layer = terrain.Layers[i];
            bool chosen = tools.Layer == idx;
            var row = new Grid { ColumnSpacing = 8 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(18) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(18) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            row.Children.Add(new TextBlock
            {
                Text = idx.ToString(),
                FontFamily = ToolControls.MonoFont(),
                Foreground = ToolControls.ThemeBrush("TextFillColorSecondaryBrush"),
                Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
                VerticalAlignment = VerticalAlignment.Center,
            });

            var swatch = new Border
            {
                Width = 16,
                Height = 16,
                CornerRadius = new CornerRadius(3),
                Background = new SolidColorBrush(SurfaceColor(layer.Surface)),
            };
            Grid.SetColumn(swatch, 1);
            row.Children.Add(swatch);

            var nameTxt = new TextBlock
            {
                Text = layer.Name,
                Style = ToolControls.ThemeStyle(chosen ? "BodyStrongTextBlockStyle" : "CaptionTextBlockStyle"),
                VerticalAlignment = VerticalAlignment.Center,
            };
            Grid.SetColumn(nameTxt, 2);
            row.Children.Add(nameTxt);

            if (chosen)
            {
                var chk = new FontIcon
                {
                    Glyph = "\uE73E",
                    FontSize = 12,
                    FontFamily = ToolControls.SymbolFont(),
                    Foreground = ToolControls.ThemeBrush("StudioAccentBrush"),
                };
                Grid.SetColumn(chk, 3);
                row.Children.Add(chk);
            }

            var btn = new Button
            {
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
                Padding = new Thickness(8, 6, 8, 6),
                Content = row,
            };
            AutomationProperties.SetAutomationId(btn, $"TerrainLayerBtn_{idx}");
            btn.Click += (_, _) =>
            {
                tools.Layer = idx;
                tools.Ground = EditTools.GroundKind.Paint;
                Refresh(terrain);
            };
            var ctx = new MenuFlyout();
            var fill = new MenuFlyoutItem { Text = "Fill terrain with this layer" };
            fill.Click += async (_, _) => await _model.EditAsync(new() { ["cmd"] = "fill_terrain_layer", ["layer_index"] = idx });
            ctx.Items.Add(fill);
            btn.ContextFlyout = ctx;
            layerStack.Children.Add(btn);
        }
        _root.Children.Add(ToolControls.MakeSectionCard("Layers", layerStack));

        _root.Children.Add(ToolControls.MakeSectionCard(
            "Ground",
            ToolControls.MakeLabeledValue("Lowest and highest change", $"{terrain.MinHeight:F1} m, {terrain.MaxHeight:F1} m"),
            ToolControls.MakeLabeledValue("Painted spots", terrain.PaintedCells.ToString("N0")),
            ToolControls.MakeLabeledValue("Hole spots", terrain.HoleCount.ToString("N0"))));
    }

    private static Color SurfaceColor(string surface) => surface switch
    {
        "sand" => Color.FromArgb(200, 224, 190, 72),
        "gravel" => Color.FromArgb(255, 132, 135, 140),
        "asphalt" => Color.FromArgb(255, 64, 66, 70),
        "grass" => Color.FromArgb(200, 62, 156, 74),
        "dirt" or "mud" => Color.FromArgb(255, 128, 88, 56),
        _ => Color.FromArgb(255, 120, 120, 120),
    };
}
