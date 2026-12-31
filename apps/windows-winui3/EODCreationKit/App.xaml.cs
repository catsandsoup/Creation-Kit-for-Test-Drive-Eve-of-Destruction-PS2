using Microsoft.UI.Xaml;

namespace EODCreationKit;

/// ledger: WF2-START-01
public sealed partial class App : Application
{
    public static MainWindow? CurrentWindow { get; private set; }

    public App()
    {
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        CurrentWindow = new MainWindow();
        CurrentWindow.Activate();
    }
}
