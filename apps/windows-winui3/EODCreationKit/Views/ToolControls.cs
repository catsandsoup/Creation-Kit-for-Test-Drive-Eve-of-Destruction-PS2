using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;

namespace EODCreationKit.Views;

/// Shared Fluent mode panel controls (`ValueSlider`, `MaterialRow`, `PathRow`, `ModeToolsPill`).
/// ledger: WF2-EDIT-01
internal static class ToolControls
{
    public static Brush ThemeBrush(string key) =>
        (Brush)Application.Current.Resources[key];

    public static Style ThemeStyle(string key) =>
        (Style)Application.Current.Resources[key];

    public static FontFamily MonoFont() =>
        (FontFamily)Application.Current.Resources["TabularMonoFontFamily"];

    public static FontFamily SymbolFont() =>
        (FontFamily)Application.Current.Resources["SymbolThemeFontFamily"];

    public static Border MakeSectionCard(string title, params UIElement[] children)
    {
        var stack = new StackPanel { Spacing = 10 };
        if (!string.IsNullOrEmpty(title))
        {
            stack.Children.Add(new TextBlock
            {
                Text = title,
                Style = ThemeStyle("BodyStrongTextBlockStyle"),
            });
        }
        foreach (var ch in children) stack.Children.Add(ch);
        return new Border
        {
            Padding = new Thickness(12),
            Background = ThemeBrush("CardBackgroundFillColorDefaultBrush"),
            BorderBrush = ThemeBrush("CardStrokeColorDefaultBrush"),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(4),
            Child = stack,
        };
    }

    public static Grid MakeLabeledValue(string label, string value, bool monospaced = true)
    {
        var g = new Grid();
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var l = new TextBlock
        {
            Text = label,
            Style = ThemeStyle("CaptionTextBlockStyle"),
            Foreground = ThemeBrush("TextFillColorSecondaryBrush"),
        };
        var v = new TextBlock
        {
            Text = value,
            HorizontalAlignment = HorizontalAlignment.Right,
            Style = ThemeStyle("CaptionTextBlockStyle"),
        };
        if (monospaced) v.FontFamily = MonoFont();
        Grid.SetColumn(v, 1);
        g.Children.Add(l);
        g.Children.Add(v);
        return g;
    }

    /// Slider committing on release (`done`) so one drag = 1 atomic Undo step, matching `ValueSlider` in Swift.
    public static Grid MakeValueSlider(
        string automationId,
        string title,
        float current,
        float min,
        float max,
        string format,
        Action<float>? live = null,
        Action<float>? done = null)
    {
        var g = new Grid { ColumnSpacing = 8 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(92) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(62) });

        var label = new TextBlock
        {
            Text = title,
            VerticalAlignment = VerticalAlignment.Center,
            Style = ThemeStyle("CaptionTextBlockStyle"),
        };

        var readout = new TextBlock
        {
            Text = string.Format(System.Globalization.CultureInfo.InvariantCulture, format, current),
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Center,
            FontFamily = MonoFont(),
            Foreground = ThemeBrush("TextFillColorSecondaryBrush"),
            Style = ThemeStyle("CaptionTextBlockStyle"),
        };

        var slider = new Slider
        {
            Minimum = min,
            Maximum = max,
            StepFrequency = (max - min) > 20f ? 0.5 : 0.05,
            Value = Math.Clamp(current, min, max),
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetAutomationId(slider, automationId);
        AutomationProperties.SetName(slider, title);

        slider.ValueChanged += (_, args) =>
        {
            float v = (float)args.NewValue;
            readout.Text = string.Format(System.Globalization.CultureInfo.InvariantCulture, format, v);
            live?.Invoke(v);
        };
        if (done is not null)
        {
            slider.PointerCaptureLost += (_, _) => done((float)slider.Value);
        }

        Grid.SetColumn(slider, 1);
        Grid.SetColumn(readout, 2);
        g.Children.Add(label);
        g.Children.Add(slider);
        g.Children.Add(readout);
        return g;
    }

    public static StackPanel MakeMaterialRow(StudioAppModel model, string? key)
    {
        var stack = new StackPanel { Spacing = 6 };
        string shortName = string.IsNullOrEmpty(key) ? "Plain" : Path.GetFileName(key);
        stack.Children.Add(MakeLabeledValue("Material", shortName, monospaced: false));

        if (model.SelectedAsset is { } asset &&
            asset.Key.StartsWith("tex/", StringComparison.Ordinal) &&
            !string.Equals(asset.Key, key, StringComparison.Ordinal))
        {
            var btn = new Button { Content = $"Use {asset.Name}" };
            AutomationProperties.SetAutomationId(btn, "MaterialUseSelectedAssetBtn");
            btn.Click += async (_, _) => await model.SetMaterialAsync(asset);
            stack.Children.Add(btn);
        }
        else
        {
            stack.Children.Add(new TextBlock
            {
                Text = "Choose a picture under Textures or Decals in the Asset Library, or drag one onto the track.",
                Foreground = ThemeBrush("TextFillColorSecondaryBrush"),
                Style = ThemeStyle("CaptionTextBlockStyle"),
                TextWrapping = TextWrapping.Wrap,
            });
        }
        return stack;
    }

    public static Button MakePathRow(StudioAppModel model, PathInfo info, string glyph)
    {
        bool chosen = model.Tools.Path == info.Path;
        var row = new Grid { ColumnSpacing = 8 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        row.Children.Add(new FontIcon
        {
            Glyph = glyph,
            FontSize = 12,
            FontFamily = SymbolFont(),
            Foreground = chosen ? ThemeBrush("StudioAccentBrush") : ThemeBrush("TextFillColorSecondaryBrush"),
        });

        var nameText = new TextBlock
        {
            Text = info.Name,
            Style = ThemeStyle(chosen ? "BodyStrongTextBlockStyle" : "CaptionTextBlockStyle"),
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(nameText, 1);
        row.Children.Add(nameText);

        var summary = new TextBlock
        {
            Text = info.SummaryText,
            FontFamily = MonoFont(),
            Foreground = ThemeBrush("TextFillColorSecondaryBrush"),
            Style = ThemeStyle("CaptionTextBlockStyle"),
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(summary, 2);
        row.Children.Add(summary);

        var btn = new Button
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Padding = new Thickness(8, 6, 8, 6),
            Content = row,
        };
        AutomationProperties.SetAutomationId(btn, $"PathRow_{info.Name}");
        btn.Click += (_, _) => model.ChoosePath(chosen ? null : info.Path);

        var ctx = new MenuFlyout();
        var del = new MenuFlyoutItem { Text = "Delete" };
        del.Click += async (_, _) => await model.DeletePathAsync(info.Path);
        ctx.Items.Add(del);
        btn.ContextFlyout = ctx;
        return btn;
    }

    public static Border MakeModeToolsPill(StudioAppModel model, EditTools tools, TrackEditMode mode, Action refreshPill)
    {
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };

        Button PillBtn(string id, string title, string glyph, bool active, Action onClick, bool enabled = true)
        {
            var b = new Button
            {
                Width = 30,
                Height = 26,
                Padding = new Thickness(0),
                IsEnabled = enabled,
                Background = active ? ThemeBrush("StudioAccentBrush") : new SolidColorBrush(Microsoft.UI.Colors.Transparent),
                BorderThickness = new Thickness(0),
                CornerRadius = new CornerRadius(4),
                Content = new FontIcon { Glyph = glyph, FontSize = 12, FontFamily = SymbolFont() },
            };
            AutomationProperties.SetAutomationId(b, id);
            AutomationProperties.SetName(b, title);
            ToolTipService.SetToolTip(b, title);
            b.Click += (_, _) =>
            {
                onClick();
                model.FocusViewportRequested();
                refreshPill();
            };
            return b;
        }

        switch (mode)
        {
            case TrackEditMode.TerrainPaint:
                foreach (var g in Enum.GetValues<EditTools.GroundKind>())
                {
                    var captured = g;
                    row.Children.Add(PillBtn(
                        $"PillGround_{captured}",
                        EditTools.GroundTitle(captured),
                        EditTools.GroundGlyph(captured),
                        tools.Ground == captured,
                        () => tools.Ground = captured));
                }
                break;

            case TrackEditMode.FoliagePaint:
                foreach (var p in Enum.GetValues<EditTools.PlantsKind>())
                {
                    var captured = p;
                    row.Children.Add(PillBtn(
                        $"PillPlant_{captured}",
                        EditTools.PlantsTitle(captured),
                        EditTools.PlantsGlyph(captured),
                        tools.Plants == captured,
                        () => tools.Plants = captured));
                }
                break;

            case TrackEditMode.TerrainDecals:
                row.Children.Add(PillBtn("PillDecalEdit", "Edit points", "\uE8B0", !tools.IsDrawing, model.FinishDrawing));
                row.Children.Add(PillBtn("PillDecalNew", "New decal", "\uE710", tools.IsDrawing, () => model.StartLine(EditTools.NewLineKind.Decal)));
                break;

            case TrackEditMode.Navigation:
            {
                bool hasRoad = model.Paths(PathKind.MainRoute).Count > 0;
                row.Children.Add(PillBtn("PillNavEdit", "Edit points", "\uE8B0", !tools.IsDrawing && !tools.RacePart.HasValue, model.FinishDrawing));
                if (!hasRoad)
                {
                    row.Children.Add(PillBtn("PillNavDrawRoad", "Draw road", "\uE816", tools.IsDrawing, () => model.StartLine(EditTools.NewLineKind.MainRoute)));
                }
                else
                {
                    row.Children.Add(PillBtn("PillNavAltRoute", "Alternative route", "\uF16A", tools.IsDrawing, () => model.StartLine(EditTools.NewLineKind.AltRoute)));
                }
                foreach (var part in Enum.GetValues<EditTools.RacePartKind>())
                {
                    var captured = part;
                    bool canUse = hasRoad || (captured is not EditTools.RacePartKind.StartLine and not EditTools.RacePartKind.Checkpoint);
                    row.Children.Add(PillBtn(
                        $"PillNavPart_{captured}",
                        EditTools.RacePartTitle(captured),
                        EditTools.RacePartGlyph(captured),
                        tools.RacePart == captured,
                        () =>
                        {
                            tools.ForgetLine();
                            tools.RacePart = captured;
                        },
                        enabled: canUse));
                }
                break;
            }
        }

        return new Border
        {
            HorizontalAlignment = HorizontalAlignment.Center,
            Padding = new Thickness(10, 6, 10, 6),
            Background = ThemeBrush("StudioHudPillBrush"),
            BorderBrush = ThemeBrush("SurfaceStrokeColorFlyoutBrush"),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(16),
            Child = row,
        };
    }
}
