using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace EODCreationKit.Views;

/// Navigation & Track Check right-docked panel mirroring WF2 `ai_navigation_panel.jpg`.
/// ledger: WF2-NAV-01
public sealed class NavigationPanelView : UserControl
{
    private readonly StudioAppModel _model;
    private readonly StackPanel _root = new() { Spacing = 12, Padding = new Thickness(12) };
    private int _checkpointCount = 4;
    private bool _wholeRoute = true;

    public NavigationPanelView(StudioAppModel model)
    {
        _model = model;
        Content = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = _root };
    }

    public void Refresh(ActiveSceneSnapshot scene)
    {
        _root.Children.Clear();
        var tools = _model.Tools;
        var road = scene.Paths.FirstOrDefault(p => p.Path.Kind == PathKind.MainRoute);

        var checkStack = new StackPanel { Spacing = 8 };
        checkStack.Children.Add(MakeCheckRow(
            "Road",
            (road?.Points ?? 0) >= 3,
            road is not null ? $"{road.LengthM / 1000f:F2} km, {road.Points} points" : "Not drawn yet"));
        checkStack.Children.Add(MakeCheckRow(
            "Start line",
            road is not null,
            road is null ? "Needs a road" : $"At point {scene.Nav.StartIndex + 1}"));
        checkStack.Children.Add(MakeCheckRow(
            "Checkpoints",
            scene.Nav.Checkpoints.Count > 0,
            scene.Nav.Checkpoints.Count.ToString()));

        var cpRow = new Grid { ColumnSpacing = 8 };
        cpRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        cpRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var cpBox = new NumberBox
        {
            Minimum = 1,
            Maximum = 32,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Inline,
            Value = _checkpointCount,
        };
        AutomationProperties.SetAutomationId(cpBox, "NavCheckpointCountBox");
        cpBox.ValueChanged += (_, a) => { if (!double.IsNaN(a.NewValue)) _checkpointCount = (int)a.NewValue; };
        var addEvenBtn = new Button
        {
            Content = "Add evenly",
            IsEnabled = (road?.Points ?? 0) >= 2,
        };
        AutomationProperties.SetAutomationId(addEvenBtn, "NavAddCheckpointsEvenlyBtn");
        addEvenBtn.Click += async (_, _) =>
            await _model.EditAsync(new() { ["cmd"] = "add_nav_checkpoints_evenly", ["count"] = _checkpointCount });
        Grid.SetColumn(addEvenBtn, 1);
        cpRow.Children.Add(cpBox);
        cpRow.Children.Add(addEvenBtn);
        checkStack.Children.Add(cpRow);

        Button? showPitBtn = null;
        if (scene.Nav.PitPoint is { } spot)
        {
            showPitBtn = new Button { Content = "Show", Padding = new Thickness(8, 2, 8, 2) };
            AutomationProperties.SetAutomationId(showPitBtn, "NavShowPitBtn");
            showPitBtn.Click += (_, _) => _model.JumpTo(spot);
        }
        checkStack.Children.Add(MakeCheckRow(
            "Pit point",
            scene.Nav.PitPoint is not null,
            scene.Nav.PitPoint is null ? "Missing" : "Placed",
            showPitBtn));

        var runCheckBtn = new Button { Content = "Check", Padding = new Thickness(8, 2, 8, 2) };
        AutomationProperties.SetAutomationId(runCheckBtn, "NavRunCheckBtn");
        runCheckBtn.Click += async (_, _) =>
        {
            await _model.CheckTrackAsync();
            Refresh(scene);
        };
        bool? checkOk = tools.Issues is null ? null : tools.Issues.Count == 0;
        string checkDetail = tools.Issues is null
            ? "Not checked"
            : (tools.Issues.Count == 0 ? "No problems" : $"{tools.Issues.Count} to look at");
        checkStack.Children.Add(MakeCheckRow("Check", checkOk, checkDetail, runCheckBtn));
        _root.Children.Add(ToolControls.MakeSectionCard("Checklist", checkStack));

        if (tools.Issues is { } issues)
        {
            var issueStack = new StackPanel { Spacing = 6 };
            if (issues.Count == 0)
            {
                issueStack.Children.Add(new TextBlock
                {
                    Text = "No problems",
                    Foreground = ToolControls.ThemeBrush("TextFillColorSecondaryBrush"),
                    Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
                });
            }
            for (int i = 0; i < issues.Count; i++)
            {
                var issue = issues[i];
                var btn = new Button
                {
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    HorizontalContentAlignment = HorizontalAlignment.Left,
                    Content = new TextBlock
                    {
                        Text = $"{(issue.IsError ? "Error" : "Warning")}: {issue.Message}",
                        TextWrapping = TextWrapping.Wrap,
                        Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
                    },
                };
                AutomationProperties.SetAutomationId(btn, $"NavIssueBtn_{i}");
                ToolTipService.SetToolTip(btn, "Show this place on the track.");
                btn.Click += (_, _) => _model.JumpTo(issue.Location);
                issueStack.Children.Add(btn);
            }
            _root.Children.Add(ToolControls.MakeSectionCard("Found by check", issueStack));
        }

        var routesStack = new StackPanel { Spacing = 6 };
        foreach (var r in _model.Paths(PathKind.MainRoute, PathKind.AltRoute))
        {
            routesStack.Children.Add(ToolControls.MakePathRow(_model, r, "\uE816"));
        }
        var drawRouteBtn = new Button { Content = road is null ? "+ Draw road" : "+ New alternative route" };
        AutomationProperties.SetAutomationId(drawRouteBtn, "NavNewRouteBtn");
        drawRouteBtn.Click += (_, _) =>
            _model.StartLine(road is null ? EditTools.NewLineKind.MainRoute : EditTools.NewLineKind.AltRoute);
        routesStack.Children.Add(drawRouteBtn);
        _root.Children.Add(ToolControls.MakeSectionCard("Routes", routesStack));

        if (_model.ChosenPath is { Path.IsRoute: true } route)
        {
            var loopToggle = new ToggleSwitch { Header = "Loop", IsOn = route.Closed };
            AutomationProperties.SetAutomationId(loopToggle, "NavRouteLoopToggle");
            loopToggle.Toggled += async (_, _) =>
                await _model.EditPathAsync(route.Path, new() { ["edit"] = "set_closed", ["closed"] = loopToggle.IsOn });

            var scopeCombo = new ComboBox { Header = "Width of", HorizontalAlignment = HorizontalAlignment.Stretch };
            AutomationProperties.SetAutomationId(scopeCombo, "NavWidthScopeCombo");
            scopeCombo.Items.Add("Whole route");
            scopeCombo.Items.Add("Chosen point");
            scopeCombo.SelectedIndex = _wholeRoute ? 0 : 1;
            scopeCombo.SelectionChanged += (_, _) => _wholeRoute = scopeCombo.SelectedIndex == 0;

            var actions = new Grid();
            var revBtn = new Button { Content = "Turn around" };
            AutomationProperties.SetAutomationId(revBtn, "NavTurnAroundBtn");
            revBtn.Click += async (_, _) => await _model.EditPathAsync(route.Path, new() { ["edit"] = "reverse" });
            var delBtn = new Button { Content = "Delete route", HorizontalAlignment = HorizontalAlignment.Right };
            AutomationProperties.SetAutomationId(delBtn, "NavDeleteRouteBtn");
            delBtn.Click += async (_, _) => await _model.DeletePathAsync(route.Path);
            actions.Children.Add(revBtn);
            actions.Children.Add(delBtn);

            float outerVal = route.OuterM ?? route.WidthM;
            _root.Children.Add(ToolControls.MakeSectionCard(
                route.Name,
                loopToggle,
                scopeCombo,
                ToolControls.MakeValueSlider(
                    "NavRaceAreaSlider", "Race area", route.WidthM, 3f, 60f, "{0:F1} m",
                    done: race => SetWidth(route, race, outerVal)),
                ToolControls.MakeValueSlider(
                    "NavOuterAreaSlider", "Outer area", outerVal, 3f, 90f, "{0:F1} m",
                    done: outer => SetWidth(route, MathF.Min(route.WidthM, outer), outer)),
                actions));
        }
    }

    private void SetWidth(PathInfo route, float race, float outer)
    {
        var change = new Dictionary<string, object?>
        {
            ["edit"] = "set_width",
            ["width_m"] = race,
            ["outer_m"] = MathF.Max(race, outer),
        };
        if (!_wholeRoute)
        {
            if (!_model.Tools.Point.HasValue)
            {
                _model.ErrorBanner = "Click a point of the route first";
                return;
            }
            change["index"] = _model.Tools.Point.Value;
        }
        _ = _model.EditPathAsync(route.Path, change);
    }

    private static Grid MakeCheckRow(string title, bool? ok, string detail, Button? button = null)
    {
        var g = new Grid { ColumnSpacing = 8 };
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        string glyph = ok == true ? "\uE73E" : ok == false ? "\uE7BA" : "\uEA3A";
        string brushKey = ok == true ? "SystemFillColorSuccessBrush"
            : ok == false ? "StudioAccentBrush"
            : "TextFillColorSecondaryBrush";

        g.Children.Add(new FontIcon
        {
            Glyph = glyph,
            FontSize = 12,
            FontFamily = ToolControls.SymbolFont(),
            Foreground = ToolControls.ThemeBrush(brushKey),
            VerticalAlignment = VerticalAlignment.Center,
        });

        var titleText = new TextBlock
        {
            Text = title,
            Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(titleText, 1);
        g.Children.Add(titleText);

        var detailText = new TextBlock
        {
            Text = detail,
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Center,
            FontFamily = ToolControls.MonoFont(),
            Foreground = ToolControls.ThemeBrush("TextFillColorSecondaryBrush"),
            Style = ToolControls.ThemeStyle("CaptionTextBlockStyle"),
        };
        Grid.SetColumn(detailText, 2);
        g.Children.Add(detailText);

        if (button is not null)
        {
            Grid.SetColumn(button, 3);
            g.Children.Add(button);
        }
        return g;
    }
}
