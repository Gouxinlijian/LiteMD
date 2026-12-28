using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace LiteMD;

public partial class App : Application
{
    public static MainWindow? MainWindow { get; private set; }

    public App()
    {
        Resources.MergedDictionaries.Add(new XamlControlsResources());
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        MainWindow = new MainWindow();
        MainWindow.Activate();
        Program.StartSingleInstanceServer(MainWindow.DispatcherQueue);
    }

    public static void ActivateFromOtherInstance(string? path)
    {
        MainWindow?.OpenFromExternal(path);
    }
}
