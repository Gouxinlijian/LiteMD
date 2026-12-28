using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading;
using LiteMD.Native;

var libraryPath = Environment.GetEnvironmentVariable("LITEMD_NATIVE_LIB");
if (string.IsNullOrEmpty(libraryPath))
{
    Console.Error.WriteLine("LITEMD_NATIVE_LIB 未设置，需指向 liblitemd_ffi 动态库");
    return 2;
}

NativeLibrary.SetDllImportResolver(typeof(LiteMdNative).Assembly, (name, _, _) =>
    name == LiteMdNative.LibraryName ? NativeLibrary.Load(libraryPath) : IntPtr.Zero);

var version = LiteMdNative.CoreVersion();
var handle = LiteMdNative.DocumentFromSource("smoke", "# 标题\n\nHello **world**\n\n- [x] done\n");
try
{
    var infoJson = LiteMdNative.DocumentInfoJson(handle);
    using (var info = JsonDocument.Parse(infoJson))
    {
        if (info.RootElement.GetProperty("block_count").GetInt32() != 3)
        {
            throw new InvalidOperationException("unexpected lazy block count");
        }
    }
    using (var meta = JsonDocument.Parse(
        LiteMdNative.DocumentMetaFromHandleJson(handle, "/smoke.md", 123)))
    {
        if (meta.RootElement.GetProperty("title").GetString() != "标题")
        {
            throw new InvalidOperationException("unexpected handle metadata title");
        }
    }
    var lazyBlocks = LiteMdNative.DocumentBlocksJson(handle, 0, 1);
    using (var lazy = JsonDocument.Parse(lazyBlocks))
    {
        if (lazy.RootElement[0].GetProperty("type").GetString() != "heading")
        {
            throw new InvalidOperationException("unexpected lazy block type");
        }
    }
    if (!LiteMdNative.DocumentOutlineJson(handle).Contains("标题"))
    {
        throw new InvalidOperationException("missing lazy outline");
    }
    using (var section = JsonDocument.Parse(
        LiteMdNative.DocumentSectionForBlockJson(handle, 0)))
    {
        if (section.RootElement.GetProperty("anchor").GetString() != "标题")
        {
            throw new InvalidOperationException("unexpected section for block");
        }
    }
    using (var anchorBlock = JsonDocument.Parse(
        LiteMdNative.DocumentBlockForAnchorJson(handle, "标题")))
    {
        if (anchorBlock.RootElement.GetInt32() != 0)
        {
            throw new InvalidOperationException("unexpected block for anchor");
        }
    }
    using (var range = JsonDocument.Parse(LiteMdNative.DocumentOutlineRangeJson(handle, 0, 1)))
    {
        if (range.RootElement.GetArrayLength() != 1
            || range.RootElement[0].GetProperty("title").GetString() != "标题")
        {
            throw new InvalidOperationException("unexpected outline range");
        }
    }
    if (LiteMdNative.DocumentOutlineSectionCount(handle) != 1
        || LiteMdNative.DocumentOutlineSectionChapterNumber(handle, 0) != 0)
    {
        throw new InvalidOperationException("unexpected section fallback outline");
    }
    if (!LiteMdNative.DocumentSearchJson(handle, "hello", false).Contains("block_index"))
    {
        throw new InvalidOperationException("missing lazy search result");
    }
    var binaryBlocks = LiteMdNative.DocumentBlocksBinary(handle, 0, 1);
    if (binaryBlocks.Length < 10
        || binaryBlocks[0] != (byte)'L'
        || binaryBlocks[1] != (byte)'M'
        || binaryBlocks[2] != (byte)'D'
        || binaryBlocks[3] != (byte)'2')
    {
        throw new InvalidOperationException("missing binary blocks header");
    }
    var binaryOutline = LiteMdNative.DocumentOutlineBinary(handle);
    if (binaryOutline.Length < 10 || binaryOutline[0] != (byte)'L')
    {
        throw new InvalidOperationException("missing binary outline header");
    }
}
finally
{
    LiteMdNative.DocumentFree(handle);
}

var streamingHandle = LiteMdNative.DocumentFromSourceStreaming("smoke", "# 标题\n\nHello **world**\n\n- [x] done\n");
try
{
    if (!LiteMdNative.DocumentIsFullyIndexed(streamingHandle))
    {
        throw new InvalidOperationException("streaming small file index did not complete");
    }
    if (LiteMdNative.DocumentBlocksBinary(streamingHandle, 0, 1).Length < 10)
    {
        throw new InvalidOperationException("missing streaming binary blocks");
    }
    var search = LiteMdNative.DocumentSearchStart(streamingHandle, "Hello", false);
    try
    {
        if (!LiteMdNative.SearchNextJson(search, 16, 1000).Contains("block_index"))
        {
            throw new InvalidOperationException("missing incremental search result");
        }
        while (!LiteMdNative.SearchIsDone(search))
        {
            _ = LiteMdNative.SearchNextJson(search, 16, 1000);
        }
    }
    finally
    {
        LiteMdNative.SearchFree(search);
    }
}
finally
{
    LiteMdNative.DocumentFree(streamingHandle);
}

var layoutHandle = LiteMdNative.LayoutNew(3, 24f);
try
{
    LiteMdNative.LayoutSetHeights(layoutHandle, 0, new[] { 10f, 20f });
    using (var info = JsonDocument.Parse(LiteMdNative.LayoutInfoJson(layoutHandle)))
    {
        if (info.RootElement.GetProperty("block_count").GetInt32() != 3
            || info.RootElement.GetProperty("total_height").GetDouble() != 54.0)
        {
            throw new InvalidOperationException("unexpected layout total");
        }
    }
    using (var range = JsonDocument.Parse(LiteMdNative.LayoutVisibleRangeJson(layoutHandle, 0, 30)))
    {
        if (range.RootElement.GetProperty("start").GetInt32() != 0
            || range.RootElement.GetProperty("end").GetInt32() != 2)
        {
            throw new InvalidOperationException("unexpected layout visible range");
        }
    }
    if (!LiteMdNative.LayoutBlockAtOffsetJson(layoutHandle, 15).Contains("\"index\":1"))
    {
        throw new InvalidOperationException("unexpected layout block lookup");
    }
    LiteMdNative.LayoutResize(layoutHandle, 4);
}
finally
{
    LiteMdNative.LayoutFree(layoutHandle);
}

var storageRoot = Path.Combine(Path.GetTempPath(), "litemd-csharp-smoke-" + Guid.NewGuid().ToString("N"));
try
{
    LiteMdNative.StorageSavePreferencesJson(storageRoot, "{\"theme\":\"dark\",\"language\":\"en\"}");
    var preferencesJson = LiteMdNative.StoragePreferencesJson(storageRoot);
    using (var preferences = JsonDocument.Parse(preferencesJson))
    {
        if (preferences.RootElement.GetProperty("theme").GetString() != "dark")
        {
            throw new InvalidOperationException("unexpected stored theme");
        }
    }
    LiteMdNative.StorageRecordRecent(storageRoot, "smoke", "/smoke.md", "标题", 1);
    var pinned = LiteMdNative.StorageToggleRecentPin(storageRoot, "smoke");
    if (pinned != true)
    {
        throw new InvalidOperationException("unexpected recent pin state");
    }
}
finally
{
    if (Directory.Exists(storageRoot))
    {
        Directory.Delete(storageRoot, recursive: true);
    }
}

var updateRoot = Path.Combine(Path.GetTempPath(), "litemd-csharp-update-" + Guid.NewGuid().ToString("N"));
Directory.CreateDirectory(updateRoot);
try
{
    var destination = Path.Combine(updateRoot, "LiteMD.dmg");
    var payload = System.Text.Encoding.UTF8.GetBytes("update payload");
    File.WriteAllBytes(destination + ".part", payload);
    File.WriteAllText(
        destination + ".part.meta",
        $"{{\"url\":\"http://127.0.0.1:1/unused\",\"etag\":null,\"total\":{payload.Length}}}");
    var download = LiteMdNative.UpdateDownloadStart(
        "http://127.0.0.1:1/unused",
        destination,
        null,
        (ulong)payload.Length,
        true);
    try
    {
        var deadline = DateTime.UtcNow.AddSeconds(5);
        while (!LiteMdNative.UpdateDownloadIsDone(download))
        {
            if (DateTime.UtcNow > deadline)
            {
                throw new InvalidOperationException("update download timeout");
            }
            Thread.Sleep(5);
        }
        var statusJson = LiteMdNative.UpdateDownloadStatusJson(download);
        using var status = JsonDocument.Parse(statusJson);
        if (status.RootElement.GetProperty("state").GetString() != "completed")
        {
            throw new InvalidOperationException("unexpected update download status");
        }
        if (File.ReadAllBytes(destination).Length != payload.Length)
        {
            throw new InvalidOperationException("update destination mismatch");
        }
    }
    finally
    {
        LiteMdNative.UpdateDownloadFree(download);
    }
}
finally
{
    if (Directory.Exists(updateRoot))
    {
        Directory.Delete(updateRoot, recursive: true);
    }
}

Console.WriteLine($"LiteMD C# P/Invoke smoke OK (core {version})");
return 0;
