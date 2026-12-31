using System.Text;
using EODCreationKit.Bridge;
using EODCreationKit.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace EODCreationKit.Views;

/// ledger: WF2-START-01
public sealed partial class NewProjectDialog : ContentDialog
{
    private readonly StudioAppModel _model;
    private bool _useTemplate;

    public NewProjectDialog(StudioAppModel model, NewProjectInitialMode initialMode)
    {
        _model = model;
        InitializeComponent();

        string user = Environment.UserName;
        AuthorBox.Text = string.IsNullOrWhiteSpace(user) ? "Creator" : user;
        ProjectNameBox.Text = "My New Mod";

        foreach (var tpl in _model.Templates)
        {
            string unit = tpl.ModelCount == 1 ? "model" : "models";
            TemplateCombo.Items.Add(new ComboBoxItem
            {
                Content = $"{tpl.DisplayName} ({tpl.ModelCount} {unit})",
                Tag = tpl.Stem,
            });
        }
        if (TemplateCombo.Items.Count > 0) TemplateCombo.SelectedIndex = 0;

        if (initialMode is NewProjectInitialMode.Template t)
        {
            _useTemplate = true;
            OriginRadios.SelectedIndex = 1;
            if (t.Selected is { } chosen)
            {
                ProjectNameBox.Text = $"{chosen.DisplayName} Remix";
                for (int i = 0; i < TemplateCombo.Items.Count; i++)
                {
                    if (TemplateCombo.Items[i] is ComboBoxItem item && Equals(item.Tag, chosen.Stem))
                    {
                        TemplateCombo.SelectedIndex = i;
                        break;
                    }
                }
            }
        }
        else
        {
            _useTemplate = false;
            OriginRadios.SelectedIndex = 0;
        }

        RebuildWeatherItems(_useTemplate);
        ApplyOriginVisibility();
        UpdateSlugPreview();
    }

    private void RebuildWeatherItems(bool selectTemplateDefault)
    {
        WeatherCombo.Items.Clear();
        WeatherCombo.Items.Add(new ComboBoxItem { Content = "Bright Day", Tag = "bright_day" });
        WeatherCombo.Items.Add(new ComboBoxItem { Content = "Overcast", Tag = "overcast" });
        WeatherCombo.Items.Add(new ComboBoxItem { Content = "Sunset", Tag = "sunset" });
        WeatherCombo.Items.Add(new ComboBoxItem { Content = "Night", Tag = "night" });
        if (_useTemplate)
        {
            WeatherCombo.Items.Add(new ComboBoxItem { Content = "Same as Template", Tag = "same_as_template" });
        }
        WeatherCombo.SelectedIndex = _useTemplate && selectTemplateDefault ? 4 : 0;
    }

    private void ApplyOriginVisibility()
    {
        BlankPanel.Visibility = _useTemplate ? Visibility.Collapsed : Visibility.Visible;
        TemplatePanel.Visibility = _useTemplate ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnOriginChanged(object sender, SelectionChangedEventArgs e)
    {
        bool next = OriginRadios.SelectedIndex == 1;
        if (next == _useTemplate) return;
        _useTemplate = next;
        RebuildWeatherItems(selectTemplateDefault: _useTemplate);
        ApplyOriginVisibility();
    }

    private void OnNamesChanged(object sender, TextChangedEventArgs e)
    {
        IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(ProjectNameBox.Text);
        UpdateSlugPreview();
    }

    private void UpdateSlugPreview()
    {
        string projSlug = Slugify(ProjectNameBox.Text);
        string trkSlug = Slugify(TrackNameBox.Text);
        TrackIdPreview.Text = $"{projSlug}__{trkSlug}";
    }

    private async void OnPrimaryButtonClick(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        var deferral = args.GetDeferral();
        IsPrimaryButtonEnabled = false;
        try
        {
            string preset = (GroundPresetCombo.SelectedItem as ComboBoxItem)?.Tag as string ?? "km5";
            string stem = (TemplateCombo.SelectedItem as ComboBoxItem)?.Tag as string
                          ?? _model.Templates.FirstOrDefault()?.Stem ?? string.Empty;
            string mode = (GameModeCombo.SelectedItem as ComboBoxItem)?.Tag as string ?? "racing";
            string weather = (WeatherCombo.SelectedItem as ComboBoxItem)?.Tag as string ?? "bright_day";

            TrackOriginSpec origin = _useTemplate
                ? new TrackOriginSpec.Template(stem, "default", CopyPlacedToggle.IsOn, CopyFoliageToggle.IsOn)
                : new TrackOriginSpec.Blank(preset);

            bool ok = await _model.CreateProjectAsync(
                ProjectNameBox.Text,
                DescriptionBox.Text,
                AuthorBox.Text,
                VersionBox.Text,
                TrackNameBox.Text,
                mode,
                weather,
                origin);
            if (!ok)
            {
                args.Cancel = true;
            }
        }
        finally
        {
            IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(ProjectNameBox.Text);
            deferral.Complete();
        }
    }

    private static string Slugify(string raw)
    {
        string lower = raw.Trim().ToLowerInvariant();
        var sb = new StringBuilder(lower.Length);
        bool prevUnderscore = false;
        foreach (char ch in lower)
        {
            if (ch is (>= 'a' and <= 'z') or (>= '0' and <= '9'))
            {
                sb.Append(ch);
                prevUnderscore = false;
            }
            else if (!prevUnderscore && sb.Length > 0)
            {
                sb.Append('_');
                prevUnderscore = true;
            }
        }
        while (sb.Length > 0 && sb[^1] == '_') sb.Length--;
        return sb.Length == 0 ? "untitled" : sb.ToString();
    }
}
