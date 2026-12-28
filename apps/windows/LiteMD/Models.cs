using System.Text.Json;
using System.Text.Json.Serialization;
using System.Collections;
using LiteMD.Native;

namespace LiteMD;

public static class Json
{
    public static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        PropertyNameCaseInsensitive = true,
    };

    public static T Parse<T>(string json) =>
        JsonSerializer.Deserialize<T>(json, Options) ?? throw new InvalidOperationException("empty JSON");

    public static string Write<T>(T value) => JsonSerializer.Serialize(value, Options);
}

public sealed class Prefs
{
    public string Theme { get; set; } = "system";
    public string Language { get; set; } = "zh-CN";
    public double FontSize { get; set; } = 16.0;
    public string FontFamily { get; set; } = "";
    public double LineHeight { get; set; } = 1.7;
    public double ContentWidth { get; set; } = 800.0;
    public bool CodeHighlight { get; set; } = true;
    public bool AutoCheckUpdates { get; set; } = true;
}

public sealed class RecentFile
{
    public string DocumentId { get; set; } = "";
    public string Path { get; set; } = "";
    public string Title { get; set; } = "";
    public ulong LastOpenedAt { get; set; }
    public bool Pinned { get; set; }
}

public sealed class RecentFiles
{
    public List<RecentFile> Entries { get; set; } = [];
}

public sealed class Bookmark
{
    public string Id { get; set; } = "";
    public string DocumentId { get; set; } = "";
    public string? Anchor { get; set; }
    public double ProgressPercent { get; set; }
    public string Title { get; set; } = "";
    public ulong CreatedAt { get; set; }
}

public sealed class Bookmarks
{
    public List<Bookmark> Items { get; set; } = [];
}

public sealed class ReadingProgress
{
    public string DocumentId { get; set; } = "";
    public string? Anchor { get; set; }
    public double ScrollTop { get; set; }
    public double ProgressPercent { get; set; }
    public string FileHash { get; set; } = "";
    public ulong UpdatedAt { get; set; }
}

public sealed class ReadingProgressList
{
    public List<ReadingProgress> Entries { get; set; } = [];
}

public sealed class DocumentMeta
{
    public string Id { get; set; } = "";
    public string Path { get; set; } = "";
    public string Title { get; set; } = "";
    public ulong Size { get; set; }
    public ulong ModifiedAt { get; set; }
    public string ContentHash { get; set; } = "";
}

public sealed class OutlineItem
{
    public byte Level { get; set; }
    public string Anchor { get; set; } = "";
    public string Title { get; set; } = "";
}

/// <summary>目录按页从 Rust 核心读取，避免大文档的数十万标题常驻托管堆。</summary>
public sealed class LazyOutline : IReadOnlyList<OutlineItem>
{
    private const int PageSize = 64;
    private const int PageLimit = 8;
    private readonly IntPtr _handle;
    private readonly int _total;
    private readonly object _lock = new();
    private readonly Dictionary<int, OutlineItem[]> _pages = [];
    private readonly List<int> _pageOrder = [];

    public static LazyOutline Empty { get; } = new();

    private LazyOutline()
    {
        _handle = IntPtr.Zero;
        _total = 0;
    }

    public LazyOutline(IntPtr handle)
    {
        _handle = handle;
        _total = (int)LiteMdNative.DocumentOutlineCount(handle);
    }

    public int Count => _total;

    public OutlineItem this[int index]
    {
        get
        {
            if (index < 0 || index >= _total || _handle == IntPtr.Zero)
                throw new ArgumentOutOfRangeException(nameof(index));
            var page = index / PageSize;
            OutlineItem[]? cached;
            lock (_lock) _pages.TryGetValue(page, out cached);
            if (cached is not null)
            {
                var offset = index - page * PageSize;
                if (offset < cached.Length) return cached[offset];
            }
            var start = page * PageSize;
            var count = Math.Min(PageSize, _total - start);
            var json = LiteMdNative.DocumentOutlineRangeJson(_handle, (uint)start, (uint)count);
            var decoded = JsonSerializer.Deserialize<OutlineItem[]>(json, Json.Options) ?? [];
            lock (_lock)
            {
                if (!_pages.ContainsKey(page))
                {
                    while (_pageOrder.Count >= PageLimit)
                    {
                        _pages.Remove(_pageOrder[0]);
                        _pageOrder.RemoveAt(0);
                    }
                    _pageOrder.Add(page);
                }
                _pages[page] = decoded;
            }
            return index - start < decoded.Length
                ? decoded[index - start]
                : new OutlineItem();
        }
    }

    public uint ChapterNumber(int index) =>
        _handle == IntPtr.Zero ? 0 : LiteMdNative.DocumentOutlineChapterNumber(_handle, (uint)index);

    public IEnumerator<OutlineItem> GetEnumerator()
    {
        for (var index = 0; index < _total; index++) yield return this[index];
    }

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}

public sealed class SearchMatch
{
    public uint BlockIndex { get; set; }
    public uint Start { get; set; }
    public uint End { get; set; }
}

public sealed class SearchResult
{
    public string Excerpt { get; set; } = "";
    public int BlockIndex { get; set; }
    public int MatchIndex { get; set; }
    public int Level { get; set; }
    public string Section { get; set; } = "";
}

public sealed class UpdateInfo
{
    public string CurrentVersion { get; set; } = "";
    public string LatestVersion { get; set; } = "";
    public bool HasUpdate { get; set; }
    public string ReleaseName { get; set; } = "";
    public string ReleaseNotes { get; set; } = "";
    public string ReleaseUrl { get; set; } = "";
    public string PublishedAt { get; set; } = "";
    public string Platform { get; set; } = "";
    public string? AssetName { get; set; }
    public string? DownloadUrl { get; set; }
    public ulong? AssetSize { get; set; }
    public string? AssetSha256 { get; set; }
}

public sealed class UpdateDownloadStatus
{
    public string State { get; set; } = "idle";
    public ulong Downloaded { get; set; }
    public ulong? Total { get; set; }
    public string Destination { get; set; } = "";
    public string? Error { get; set; }
}
