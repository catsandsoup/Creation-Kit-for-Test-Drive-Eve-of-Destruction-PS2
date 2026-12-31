using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace EODCreationKit.Views;

/// Terrain Decals right-docked panel mirroring WF2 `tutorial_decals_add.jpg`.
/// ledger: WF2-DECALS-01
public sealed class TerrainDecalsPanelView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly StackPanel _root = new() { Spacing = 12, Padding = new Thickness(12) };

    public TerrainDecalsPanelView(StudioAppModel model)
    {
        _model = model;
        Content = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = _root };
    }

    public void Refresh()
    {
        _root.Children.Clear();
        var decals = _model.Paths(PathKind.Decal);

        var listStack = new StackPanel { Spacing = 6 };
        foreach (var d in decals)
        {
            listStack.Children.Add(ToolControls.MakePathRow(_model, d, "\uE8B9"));
        }
        var newBtn = new Button { Content = "+ New decal" };
        AutomationProperties.SetAutomationId(newBtn, "DecalsNewDecalBtn");
        newBtn.Click += (_, _) => _model.StartLine(EditTools.NewLineKind.Decal);
        listStack.Children.Add(newBtn);
        _root.Children.Add(ToolControls.MakeSectionCard($"Decals ({decals.Count})", listStack));

        if (_model.ChosenPath is { Path.Kind: PathKind.Decal } decal)
        {
            var prioBox = new NumberBox
            {
                Header = "Priority",
                SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
                Value = decal.Priority,
            };
            AutomationProperties.SetAutomationId(prioBox, "DecalPriorityBox");
            ToolTipService.SetToolTip(prioBox, "Decals with a higher priority lie on top.");
            prioBox.ValueChanged += (_, a) =>
            {
                if (!double.IsNaN(a.NewValue) && (int)a.NewValue != decal.Priority)
                {
                    ChangeDecal(decal, new() { ["priority"] = (int)a.NewValue });
                }
            };

            var visToggle = new ToggleSwitch { Header = "Visible", IsOn = decal.Visible };
            AutomationProperties.SetAutomationId(visToggle, "DecalVisibleToggle");
            visToggle.Toggled += (_, _) => ChangeDecal(decal, new() { ["visible"] = visToggle.IsOn });

            _root.Children.Add(ToolControls.MakeSectionCard(
                "Geometry",
                ToolControls.MakeValueSlider(
                    "DecalWidthSlider", "Width", decal.WidthM, 0.2f, 30f, "{0:F1} m",
                    done: w => ChangeDecal(decal, new() { ["width_m"] = w })),
                prioBox,
                visToggle));

            _root.Children.Add(ToolControls.MakeSectionCard(
                "Material",
                ToolControls.MakeMaterialRow(_model, decal.MaterialKey)));

            var delBtn = new Button { Content = "Delete decal" };
            AutomationProperties.SetAutomationId(delBtn, "DecalDeleteBtn");
            delBtn.Click += async (_, _) => await _model.DeletePathAsync(decal.Path);
            _root.Children.Add(ToolControls.MakeSectionCard(string.Empty, delBtn));
        }
        else
        {
            _root.Children.Add(ToolControls.MakeSectionCard(
                "New decals",
                ToolControls.MakeValueSlider(
                    "NewDecalWidthSlider", "Width", _model.Tools.LineWidth, 0.2f, 30f, "{0:F1} m",
                    live: w => _model.Tools.LineWidth = w),
                ToolControls.MakeMaterialRow(_model, _model.Tools.LineMaterial)));
        }
    }

    private void ChangeDecal(PathInfo decal, Dictionary<string, object?> fields)
    {
        fields["cmd"] = "update_terrain_decal";
        fields["decal_id"] = decal.Path.Id ?? 0UL;
        _ = _model.EditAsync(fields);
    }
}

/// Foliage Paint right-docked panel mirroring WF2 Foliage Painter.
/// ledger: WF2-FOLIAGE-01
public sealed class FoliagePaintPanelView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly StackPanel _root = new() { Spacing = 12, Padding = new Thickness(12) };

    public FoliagePaintPanelView(StudioAppModel model)
    {
        _model = model;
        Content = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = _root };
    }

    public void Refresh(int foliageCount)
    {
        _root.Children.Clear();
        var tools = _model.Tools;

        var toolCombo = new ComboBox { Header = "Tool", HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetAutomationId(toolCombo, "FoliageToolCombo");
        var all = Enum.GetValues<EditTools.PlantsKind>();
        foreach (var p in all) toolCombo.Items.Add(EditTools.PlantsTitle(p));
        toolCombo.SelectedIndex = Array.IndexOf(all, tools.Plants);
        toolCombo.SelectionChanged += (_, _) =>
        {
            if (toolCombo.SelectedIndex >= 0)
            {
                tools.Plants = all[toolCombo.SelectedIndex];
                Refresh(foliageCount);
            }
        };
        _root.Children.Add(ToolControls.MakeSectionCard("Tool", toolCombo));

        if (tools.Plants == EditTools.PlantsKind.Paint)
        {
            var kindsStack = new StackPanel { Spacing = 6 };
            foreach (var kind in tools.PlantKinds)
            {
                var captured = kind;
                var row = new Grid();
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                row.Children.Add(new TextBlock
                {
                    Text = captured.Name,
                    VerticalAlignment = VerticalAlignment.Center,
                    Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
                });
                var rm = new Button { Content = "Remove", Padding = new Thickness(6, 2, 6, 2) };
                AutomationProperties.SetAutomationId(rm, $"FoliageRemoveKind_{captured.Name}");
                rm.Click += (_, _) =>
                {
                    tools.PlantKinds = tools.PlantKinds.Where(k => k != captured).ToList();
                    Refresh(foliageCount);
                };
                Grid.SetColumn(rm, 1);
                row.Children.Add(rm);
                kindsStack.Children.Add(row);
            }
            if (_model.SelectedAsset is { Tab: AssetTab.Objects } asset && !tools.PlantKinds.Contains(asset))
            {
                var addBtn = new Button { Content = $"+ Add {asset.Name}" };
                AutomationProperties.SetAutomationId(addBtn, "FoliageAddSelectedAssetBtn");
                addBtn.Click += (_, _) =>
                {
                    var next = new List<AssetSearchItem>(tools.PlantKinds) { asset };
                    tools.PlantKinds = next;
                    Refresh(foliageCount);
                };
                kindsStack.Children.Add(addBtn);
            }
            else if (tools.PlantKinds.Count == 0)
            {
                kindsStack.Children.Add(new TextBlock
                {
                    Text = "Click a tree, bush or any other object in the Asset Library, then add it here.",
                    Foreground = ToolControls.ThemeBrush("TextFillColorSecondaryBrush"),
                    Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
                    TextWrapping = TextWrapping.Wrap,
                });
            }
            _root.Children.Add(ToolControls.MakeSectionCard("Plants to paint", kindsStack));
        }

        var brushItems = new List<UIElement>
        {
            ToolControls.MakeValueSlider("FoliageSizeSlider", "Size", tools.PlantSize, 0.5f, 80f, "{0:F1} m", v => tools.PlantSize = v),
        };
        if (tools.Plants == EditTools.PlantsKind.Paint)
        {
            brushItems.Add(ToolControls.MakeValueSlider("FoliageDensitySlider", "Density", tools.PlantDensity, 0.1f, 20f, "{0:F1}", v => tools.PlantDensity = v));
            brushItems.Add(ToolControls.MakeValueSlider("FoliageSlopeSlider", "Steepest slope", tools.PlantSlope, 5f, 89f, "{0:F0}°", v => tools.PlantSlope = v));
            brushItems.Add(ToolControls.MakeValueSlider("FoliageMinScaleSlider", "Smallest", tools.PlantMinScale, 0.1f, 4f, "{0:F2}x", v => tools.PlantMinScale = v));
            brushItems.Add(ToolControls.MakeValueSlider("FoliageMaxScaleSlider", "Largest", tools.PlantMaxScale, 0.1f, 4f, "{0:F2}x", v => tools.PlantMaxScale = v));
        }
        _root.Children.Add(ToolControls.MakeSectionCard("Brush settings", brushItems.ToArray()));

        var clearBtn = new Button { Content = "Remove all", IsEnabled = foliageCount > 0 };
        AutomationProperties.SetAutomationId(clearBtn, "FoliageRemoveAllBtn");
        clearBtn.Click += async (_, _) => await _model.EditAsync(new() { ["cmd"] = "clear_foliage" });
        _root.Children.Add(ToolControls.MakeSectionCard(
            "Planted",
            ToolControls.MakeLabeledValue("Plants", foliageCount.ToString("N0")),
            clearBtn));
    }
}
