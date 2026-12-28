using System.Diagnostics;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Runtime.InteropServices;
using LiteMD.Native;

namespace LiteMD;

/// <summary>版本检查由 Rust 内核解析，Windows 壳只负责网络请求与打开安装包。</summary>
public static class UpdateService
{
    private const string LatestReleaseUrl = "https://api.github.com/repos/Gouxinlijian/LiteMD/releases/latest";
    private static readonly HttpClient Client = CreateClient();

    public static string PlatformKey =>
        RuntimeInformation.ProcessArchitecture == Architecture.Arm64
            ? "windows-arm64"
            : "windows-x64";

    private static HttpClient CreateClient()
    {
        var client = new HttpClient { Timeout = TimeSpan.FromSeconds(30) };
        client.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("LiteMD", "0.1.0"));
        client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        return client;
    }

    public static async Task<UpdateInfo> CheckAsync(CancellationToken cancellationToken = default)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, LatestReleaseUrl);
        using var response = await Client.SendAsync(request, cancellationToken).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        var json = await response.Content.ReadAsStringAsync(cancellationToken).ConfigureAwait(false);
        return Json.Parse<UpdateInfo>(
            LiteMdNative.UpdateInfoJson(json, LiteMdNative.CoreVersion(), PlatformKey));
    }

    public static async Task<string> DownloadAsync(
        UpdateInfo info,
        IProgress<double>? progress,
        CancellationToken cancellationToken = default)
    {
        if (string.IsNullOrWhiteSpace(info.DownloadUrl))
        {
            throw new InvalidOperationException(Loc.T("该发布没有可下载的 Windows 安装包。"));
        }
        if (!Uri.TryCreate(info.DownloadUrl, UriKind.Absolute, out var uri) ||
            (uri.Scheme != Uri.UriSchemeHttps && uri.Scheme != Uri.UriSchemeHttp))
        {
            throw new InvalidOperationException(Loc.T("下载地址无效。"));
        }

        var safeName = Path.GetFileName(info.AssetName ?? uri.Segments.LastOrDefault() ?? "LiteMD-setup.exe");
        if (string.IsNullOrWhiteSpace(safeName))
        {
            safeName = "LiteMD-setup.exe";
        }
        var directory = Path.Combine(Path.GetTempPath(), "LiteMD-updates");
        Directory.CreateDirectory(directory);
        var destination = Path.Combine(directory, safeName);
        var handle = LiteMdNative.UpdateDownloadStart(
            info.DownloadUrl,
            destination,
            info.AssetSha256,
            info.AssetSize,
            resume: true);
        if (handle == IntPtr.Zero)
        {
            throw new InvalidOperationException(Loc.T("下载安装包失败。"));
        }
        try
        {
            while (true)
            {
                cancellationToken.ThrowIfCancellationRequested();
                var status = Json.Parse<UpdateDownloadStatus>(
                    LiteMdNative.UpdateDownloadStatusJson(handle));
                if (status.State is "failed" or "cancelled")
                {
                    throw new InvalidOperationException(status.Error ?? Loc.T("下载安装包失败。"));
                }
                if (status.Total is > 0)
                {
                    progress?.Report(Math.Clamp((double)status.Downloaded / status.Total.Value, 0.0, 1.0));
                }
                else if (status.State == "verifying")
                {
                    progress?.Report(1.0);
                }
                if (status.State == "completed")
                {
                    progress?.Report(1.0);
                    return status.Destination.Length > 0 ? status.Destination : destination;
                }
                if (LiteMdNative.UpdateDownloadIsDone(handle))
                {
                    var final = Json.Parse<UpdateDownloadStatus>(
                        LiteMdNative.UpdateDownloadStatusJson(handle));
                    if (final.State == "completed")
                    {
                        progress?.Report(1.0);
                        return final.Destination.Length > 0 ? final.Destination : destination;
                    }
                    throw new InvalidOperationException(final.Error ?? Loc.T("下载安装包失败。"));
                }
                await Task.Delay(100, cancellationToken).ConfigureAwait(false);
            }
        }
        finally
        {
            try
            {
                LiteMdNative.UpdateDownloadCancel(handle);
            }
            catch
            {
                // The download may already have finished; the handle is always freed below.
            }
            LiteMdNative.UpdateDownloadFree(handle);
        }
    }

    public static void OpenInstaller(string path)
    {
        Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
    }
}
