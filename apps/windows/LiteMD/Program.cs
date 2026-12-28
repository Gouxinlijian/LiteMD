using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace LiteMD;

public static class Program
{
    private static SingleInstance? _singleInstance;

    [STAThread]
    private static void Main(string[] args)
    {
        var instance = new SingleInstance();
        _singleInstance = instance;
        var path = args.FirstOrDefault(IsMarkdownPath);
        if (!instance.IsPrimary && instance.SendToPrimary(path))
        {
            instance.Dispose();
            _singleInstance = null;
            return;
        }

        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(_ =>
        {
            var queue = DispatcherQueue.GetForCurrentThread();
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(queue));
            new App();
        });
        instance.Dispose();
        _singleInstance = null;
    }

    public static void StartSingleInstanceServer(DispatcherQueue queue) =>
        _singleInstance?.StartServer(queue);

    private static bool IsMarkdownPath(string path) =>
        path.EndsWith(".md", StringComparison.OrdinalIgnoreCase) ||
        path.EndsWith(".markdown", StringComparison.OrdinalIgnoreCase) ||
        path.EndsWith(".txt", StringComparison.OrdinalIgnoreCase);
}
