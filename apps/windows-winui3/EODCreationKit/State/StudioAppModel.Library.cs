using EODCreationKit.Bridge;

namespace EODCreationKit.State;

/// Bootstrap, retail indexing and asset search.
/// ledger: EOD-RETAIL-01
public sealed partial class StudioAppModel
{
    public async Task BootstrapAsync()
    {
        try
        {
            var status = await Client.DetectRetailAsync();
            var summary = await Client.CatalogSummaryAsync();
            var projData = await Client.ListProjectsAsync();
            RetailStatus = status;
            CatalogSummary = summary;
            ProjectsDir = projData.ProjectsDir;
            Projects = projData.Projects;

            if (summary.Indexed) await LoadIndexedDataAsync();
            else if (status.DiscValid) await ReindexRetailAssetsAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public async Task ReindexRetailAssetsAsync()
    {
        if (IsIndexing) return;
        IsIndexing = true;
        ErrorBanner = null;
        ShowStatusToast("Indexing retail archives in Rust...", autoDismiss: false);
        try
        {
            var outcome = await Client.IndexRetailAssetsAsync();
            ShowStatusToast(outcome.Message);
            CatalogSummary = await Client.CatalogSummaryAsync();
            await LoadIndexedDataAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
            StatusBanner = null;
        }
        finally
        {
            IsIndexing = false;
        }
    }

    public async Task LoadIndexedDataAsync()
    {
        try
        {
            Templates = await Client.ListTemplatesAsync();
            await RefreshAssetsNowAsync();
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

    public void ScheduleAssetSearch()
    {
        _searchCts?.Cancel();
        var cts = new CancellationTokenSource();
        _searchCts = cts;
        _ = Task.Run(async () =>
        {
            try
            {
                await Task.Delay(90, cts.Token);
                Dispatcher.Post(() => _ = RefreshAssetsNowAsync());
            }
            catch (OperationCanceledException) { }
        });
    }

    public async Task RefreshAssetsNowAsync()
    {
        var tab = ActiveTab;
        string query = AssetSearchText;
        string? cat = tab == AssetTab.Objects ? SelectedCategory : null;
        try
        {
            var res = await Client.QueryAssetsAsync(tab, query, cat, limit: 240);
            AssetResult = res;
            if (SelectedAsset is not null && !res.Items.Contains(SelectedAsset))
            {
                SelectedAsset = res.Items.FirstOrDefault();
            }
        }
        catch (Exception ex)
        {
            ErrorBanner = ex.Message;
        }
    }

}
