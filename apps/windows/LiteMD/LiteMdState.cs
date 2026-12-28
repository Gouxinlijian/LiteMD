using System.Text;
using System.Text.Json;
using System.Threading;
using LiteMD.Native;

namespace LiteMD;

/// <summary>Windows 壳的状态与存储协调层，所有业务数据经由 Rust 内核/存储 FFI。</summary>
public sealed class LiteMdState
{
    public string Root { get; }
    public Prefs Prefs { get; private set; } = new();
    public List<RecentFile> Recent { get; private set; } = [];
    public List<Bookmark> Bookmarks { get; private set; } = [];
    public List<ReadingProgress> Progress { get; private set; } = [];

    public string? CurrentPath { get; private set; }
    public bool HasDocument => _document != IntPtr.Zero;
    public DocumentMeta? Meta { get; private set; }
    public int BlockCount { get; private set; }
    public LazyOutline Outline { get; private set; } = LazyOutline.Empty;
    public ReadingProgress? PendingRestore { get; private set; }
    public bool DeferredRestoreReady { get; private set; }
    public bool IsFullyIndexed
    {
        get
        {
            lock (_documentLock)
            {
                return _document != IntPtr.Zero && LiteMdNative.DocumentIsFullyIndexed(_document);
            }
        }
    }
    public IntPtr DocumentHandle
    {
        get
        {
            lock (_documentLock) return _document;
        }
    }
    private int _wordCount;
    private IntPtr _document = IntPtr.Zero;
    private readonly object _documentLock = new();
    private readonly Dictionary<int, JsonElement> _blockCache = new();
    private const int BlockCacheLimit = 160;
    private ReadingProgress? _pendingRestoreEntry;
    private bool _restorePending;

    public event Action? Changed;

    public LiteMdState(string? root = null)
    {
        Root = root ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "LiteMD");
        Directory.CreateDirectory(Root);
        ReloadAll();
    }

    public void ReloadAll()
    {
        ReloadPreferences();
        ReloadRecent();
        ReloadBookmarks();
        ReloadProgress();
    }

    public void ReloadPreferences()
    {
        try { Prefs = Json.Parse<Prefs>(LiteMdNative.StoragePreferencesJson(Root)); }
        catch { Prefs = new Prefs(); }
    }

    public void ReloadRecent()
    {
        try { Recent = Json.Parse<RecentFiles>(LiteMdNative.StorageRecentFilesJson(Root)).Entries; }
        catch { Recent = []; }
    }

    public void ReloadBookmarks()
    {
        try { Bookmarks = Json.Parse<Bookmarks>(LiteMdNative.StorageBookmarksJson(Root)).Items; }
        catch { Bookmarks = []; }
    }

    public void ReloadProgress()
    {
        try { Progress = Json.Parse<ReadingProgressList>(LiteMdNative.StorageReadingProgressJson(Root)).Entries; }
        catch { Progress = []; }
    }

    public void SavePreferences()
    {
        LiteMdNative.StorageSavePreferencesJson(Root, Json.Write(Prefs));
        Changed?.Invoke();
    }

    public void OpenDocument(string path)
    {
        var fullPath = Path.GetFullPath(path);
        var now = NowMs();
        var handle = LiteMdNative.DocumentOpenStreaming(fullPath, fullPath);
        try
        {
            var meta = Json.Parse<DocumentMeta>(
                LiteMdNative.DocumentMetaFromHandleJson(handle, fullPath, now));
            using var info = JsonDocument.Parse(LiteMdNative.DocumentInfoJson(handle));
            var blockCount = info.RootElement.GetProperty("block_count").GetUInt32();
            var wordCount = info.RootElement.GetProperty("word_count").GetInt32();
            var fullyIndexed = LiteMdNative.DocumentIsFullyIndexed(handle);
            var outline = new LazyOutline(handle);

            LiteMdNative.StorageRecordRecent(Root, meta.Id, fullPath, meta.Title, now);
            ReloadRecent();

            IntPtr previous;
            lock (_documentLock)
            {
                previous = _document;
                _document = handle;
                CurrentPath = fullPath;
                _wordCount = wordCount;
                Meta = meta;
                BlockCount = (int)blockCount;
                Outline = outline;
                var entry = Progress.FirstOrDefault(item => item.DocumentId == meta.Id);
                // 预览索引的块数量远小于全量索引，必须等后台索引完成后再恢复位置。
                PendingRestore = fullyIndexed ? entry : null;
                _pendingRestoreEntry = fullyIndexed ? null : entry;
                _restorePending = !fullyIndexed && entry is not null;
                DeferredRestoreReady = false;
                _blockCache.Clear();
            }
            if (previous != IntPtr.Zero)
            {
                LiteMdNative.DocumentFree(previous);
            }
            Changed?.Invoke();
        }
        catch
        {
            LiteMdNative.DocumentFree(handle);
            throw;
        }
    }

    public void CloseDocument()
    {
        lock (_documentLock)
        {
            if (_document != IntPtr.Zero)
            {
                LiteMdNative.DocumentFree(_document);
                _document = IntPtr.Zero;
            }
            CurrentPath = null;
            _wordCount = 0;
            Meta = null;
            BlockCount = 0;
            Outline = LazyOutline.Empty;
            PendingRestore = null;
            _pendingRestoreEntry = null;
            _restorePending = false;
            DeferredRestoreReady = false;
            _blockCache.Clear();
        }
        Changed?.Invoke();
    }

    /// <summary>流式索引完成后刷新块数/大纲，不重新读取整篇源码。</summary>
    public bool RefreshAfterIndexing()
    {
        bool updated;
        lock (_documentLock)
        {
            if (_document == IntPtr.Zero || !LiteMdNative.DocumentIsFullyIndexed(_document))
            {
                return false;
            }
            using var info = JsonDocument.Parse(LiteMdNative.DocumentInfoJson(_document));
            BlockCount = (int)info.RootElement.GetProperty("block_count").GetUInt32();
            _wordCount = info.RootElement.GetProperty("word_count").GetInt32();
            Outline = new LazyOutline(_document);
            if (Meta is not null && CurrentPath is not null)
            {
                try
                {
                    Meta = Json.Parse<DocumentMeta>(
                        LiteMdNative.DocumentMetaFromHandleJson(_document, CurrentPath, Meta.ModifiedAt));
                }
                catch
                {
                    // 元数据刷新失败不阻断正文索引完成；进度仍可保存。
                }
            }
            if (_pendingRestoreEntry is not null)
            {
                PendingRestore = _pendingRestoreEntry;
                _pendingRestoreEntry = null;
                DeferredRestoreReady = true;
            }
            _blockCache.Clear();
            updated = true;
        }
        if (updated) Changed?.Invoke();
        return updated;
    }

    public void CompleteRestore()
    {
        _restorePending = false;
        DeferredRestoreReady = false;
    }

    /// <summary>按索引取块；平台虚拟列表只请求可见范围，避免把整篇块复制进托管内存。</summary>
    public JsonElement Block(int index)
    {
        var range = BlockRange(index, 1);
        return range.Count > 0 ? range[0] : default;
    }

    public IReadOnlyList<JsonElement> BlockRange(int start, int count)
    {
        if (start < 0 || count <= 0) return [];
        lock (_documentLock)
        {
            if (_document == IntPtr.Zero) return [];
            var actual = Math.Min(count, Math.Max(0, BlockCount - start));
            if (actual <= 0) return [];
            var result = new List<JsonElement>(actual);
            var missing = false;
            for (var i = start; i < start + actual; i++)
            {
                if (!_blockCache.ContainsKey(i))
                {
                    missing = true;
                    break;
                }
            }
            if (!missing)
            {
                for (var i = start; i < start + actual; i++)
                {
                    result.Add(_blockCache[i]);
                }
                return result;
            }
            using var chunk = JsonDocument.Parse(
                LiteMdNative.DocumentBlocksJson(_document, (uint)start, (uint)actual));
            var index = start;
            foreach (var block in chunk.RootElement.EnumerateArray())
            {
                if (index >= start + actual) break;
                var clone = block.Clone();
                _blockCache[index++] = clone;
                result.Add(clone);
            }
            if (_blockCache.Count > BlockCacheLimit) _blockCache.Clear();
            return result;
        }
    }

    /// <summary>按大纲锚点定位文档块，供虚拟列表直接跳转。</summary>
    public int? BlockIndexForAnchor(string anchor)
    {
        lock (_documentLock)
        {
            if (_document == IntPtr.Zero || string.IsNullOrEmpty(anchor)) return null;
            var json = LiteMdNative.DocumentBlockForAnchorJson(_document, anchor);
            if (string.IsNullOrWhiteSpace(json) || json == "null") return null;
            return JsonSerializer.Deserialize<int?>(json, Json.Options);
        }
    }

    /// <summary>返回指定块所属小节，不解析正文。</summary>
    public OutlineItem? SectionForBlock(int blockIndex)
    {
        lock (_documentLock)
        {
            if (_document == IntPtr.Zero || blockIndex < 0 || blockIndex >= BlockCount) return null;
            var json = LiteMdNative.DocumentSectionForBlockJson(_document, (uint)blockIndex);
            if (string.IsNullOrWhiteSpace(json) || json == "null") return null;
            return JsonSerializer.Deserialize<OutlineItem>(json, Json.Options);
        }
    }

    public double ProgressFor(string documentId) =>
        Progress.FirstOrDefault(item => item.DocumentId == documentId)?.ProgressPercent ?? 0.0;

    public void SaveProgress(string? anchor, double scrollTop, double percent)
    {
        // 流式打开时后台索引尚未生成文件 hash；此时写入会清掉已有进度校验信息。
        if (Meta is null || string.IsNullOrEmpty(Meta.ContentHash)) return;
        if (_restorePending) return;
        var progress = new ReadingProgress
        {
            DocumentId = Meta.Id,
            Anchor = anchor,
            ScrollTop = Math.Max(0, scrollTop),
            ProgressPercent = Math.Clamp(percent, 0.0, 100.0),
            FileHash = Meta.ContentHash,
            UpdatedAt = NowMs(),
        };
        try
        {
            LiteMdNative.StorageUpsertReadingProgressJson(Root, Json.Write(progress));
            ReloadProgress();
        }
        catch
        {
            // 进度写入失败不打断阅读。
        }
    }

    public Bookmark? AddBookmark(string title, string? anchor, double percent)
    {
        if (Meta is null) return null;
        var bookmark = new Bookmark
        {
            DocumentId = Meta.Id,
            Anchor = anchor,
            ProgressPercent = Math.Clamp(percent, 0.0, 100.0),
            Title = title,
            CreatedAt = NowMs(),
        };
        try
        {
            var saved = Json.Parse<Bookmark>(
                LiteMdNative.StorageAddBookmarkJson(Root, Json.Write(bookmark)));
            ReloadBookmarks();
            Changed?.Invoke();
            return saved;
        }
        catch
        {
            return null;
        }
    }

    public bool RemoveBookmark(string id)
    {
        var removed = LiteMdNative.StorageRemoveBookmark(Root, id);
        ReloadBookmarks();
        Changed?.Invoke();
        return removed;
    }

    public void TogglePin(string documentId)
    {
        LiteMdNative.StorageToggleRecentPin(Root, documentId);
        ReloadRecent();
        Changed?.Invoke();
    }

    public void RemoveRecent(string documentId)
    {
        LiteMdNative.StorageRemoveRecent(Root, documentId);
        ReloadRecent();
        Changed?.Invoke();
    }

    public List<Bookmark> BookmarksFor(string? documentId) =>
        string.IsNullOrEmpty(documentId)
            ? Bookmarks.OrderBy(item => item.DocumentId).ThenBy(item => item.ProgressPercent).ToList()
            : Bookmarks.Where(item => item.DocumentId == documentId)
                .OrderBy(item => item.ProgressPercent)
                .ToList();

    public IReadOnlyList<SearchResult> Search(string query, bool caseSensitive = false)
    {
        lock (_documentLock)
        {
            if (string.IsNullOrEmpty(query) || _document == IntPtr.Zero) return [];
            var json = LiteMdNative.DocumentSearchJson(_document, query, caseSensitive);
            var matches = JsonSerializer.Deserialize<List<SearchMatch>>(json, Json.Options) ?? [];
            return BuildSearchResultsUnlocked(matches);
        }
    }

    public IntPtr StartSearch(string query, bool caseSensitive = false)
        => StartSearch(query, caseSensitive, out _);

    public IntPtr StartSearch(string query, bool caseSensitive, out IntPtr documentHandle)
    {
        lock (_documentLock)
        {
            documentHandle = _document;
            if (string.IsNullOrEmpty(query) || _document == IntPtr.Zero) return IntPtr.Zero;
            return LiteMdNative.DocumentSearchStart(_document, query, caseSensitive);
        }
    }

    public IReadOnlyList<SearchResult> BuildSearchResults(IEnumerable<SearchMatch> matches, IntPtr documentHandle)
    {
        lock (_documentLock)
        {
            if (documentHandle == IntPtr.Zero || documentHandle != _document) return [];
            return BuildSearchResultsUnlocked(matches);
        }
    }

    private IReadOnlyList<SearchResult> BuildSearchResultsUnlocked(IEnumerable<SearchMatch> matches)
    {
        var results = new List<SearchResult>();
        foreach (var match in matches)
        {
            if (match.BlockIndex >= BlockCount) continue;
            var block = Block((int)match.BlockIndex);
            if (block.ValueKind == JsonValueKind.Undefined) continue;
            var text = PlainText(block);
            var excerpt = MakeExcerpt(text, (int)match.Start, (int)match.End);
            var section = SectionFor((int)match.BlockIndex);
            results.Add(new SearchResult
            {
                Excerpt = excerpt,
                BlockIndex = (int)match.BlockIndex,
                MatchIndex = results.Count,
                Section = section.Title,
                Level = section.Level,
            });
        }
        return results;
    }

    public string WordCount()
    {
        if (Meta is null) return Loc.T("0 字");
        return Loc.F("{0:N0} 字", _wordCount);
    }

    public string PlainTextOfBlock(int index) =>
        index >= 0 && index < BlockCount ? PlainText(Block(index)) : "";

    private (string Title, int Level) SectionFor(int blockIndex)
    {
        if (_document == IntPtr.Zero) return (Loc.T("文档开头"), 0);
        var json = LiteMdNative.DocumentSectionForBlockJson(_document, (uint)blockIndex);
        if (!string.IsNullOrEmpty(json) && json != "null")
        {
            var item = JsonSerializer.Deserialize<OutlineItem>(json, Json.Options);
            if (item is not null) return (item.Title, item.Level);
        }
        return (Loc.T("文档开头"), 0);
    }

    public static string PlainText(JsonElement block)
    {
        var builder = new StringBuilder();
        AppendBlockText(block, builder);
        return builder.ToString();
    }

    private static void AppendBlockText(JsonElement block, StringBuilder builder)
    {
        switch (GetString(block, "type"))
        {
            case "heading":
            case "paragraph":
                if (block.TryGetProperty("inlines", out var inlines)) AppendInlines(inlines, builder);
                break;
            case "code_block":
                builder.Append(GetString(block, "code"));
                break;
            case "list":
                if (block.TryGetProperty("items", out var items) && items.ValueKind == JsonValueKind.Array)
                {
                    foreach (var item in items.EnumerateArray())
                    {
                        if (item.TryGetProperty("blocks", out var itemBlocks))
                        {
                            foreach (var child in itemBlocks.EnumerateArray()) AppendBlockText(child, builder);
                        }
                    }
                }
                break;
            case "block_quote":
                if (block.TryGetProperty("blocks", out var quoteBlocks))
                {
                    foreach (var child in quoteBlocks.EnumerateArray()) AppendBlockText(child, builder);
                }
                break;
            case "table":
                AppendTableText(block, builder);
                break;
            case "html":
                builder.Append(GetString(block, "html"));
                break;
        }
    }

    private static void AppendTableText(JsonElement block, StringBuilder builder)
    {
        if (block.TryGetProperty("header", out var header))
        {
            foreach (var cell in header.EnumerateArray()) AppendInlines(cell, builder);
        }
        if (block.TryGetProperty("rows", out var rows))
        {
            foreach (var row in rows.EnumerateArray())
            {
                foreach (var cell in row.EnumerateArray()) AppendInlines(cell, builder);
            }
        }
    }

    private static void AppendInlines(JsonElement inlines, StringBuilder builder)
    {
        if (inlines.ValueKind != JsonValueKind.Array) return;
        foreach (var inline in inlines.EnumerateArray())
        {
            switch (GetString(inline, "type"))
            {
                case "text":
                case "code":
                    builder.Append(GetString(inline, "text"));
                    break;
                case "image":
                    var alt = GetString(inline, "alt");
                    if (!string.IsNullOrEmpty(alt)) builder.Append(alt);
                    break;
                case "soft_break":
                case "hard_break":
                    builder.Append('\n');
                    break;
                case "emphasis":
                case "strong":
                case "strikethrough":
                case "link":
                    if (inline.TryGetProperty("children", out var children)) AppendInlines(children, builder);
                    break;
                case "html":
                    builder.Append(GetString(inline, "html"));
                    break;
            }
        }
    }

    private static string MakeExcerpt(string text, int startByte, int endByte)
    {
        var bytes = Encoding.UTF8.GetBytes(text);
        var start = Math.Clamp(startByte, 0, bytes.Length);
        var end = Math.Clamp(endByte, start, bytes.Length);
        var before = Encoding.UTF8.GetString(bytes, 0, start);
        var beforeTail = before.Length > 38 ? before[^38..] : before;
        var match = Encoding.UTF8.GetString(bytes, start, end - start);
        var afterBytes = bytes.Length - end;
        var after = Encoding.UTF8.GetString(bytes, end, Math.Min(afterBytes, 90));
        var suffix = after.Length > 50 ? after[..50] : after;
        var excerpt = (beforeTail.Length > 0 ? "…" : "") + beforeTail +
                      (match.Length > 0 ? $"「{match}」" : "") + suffix + (after.Length > 50 ? "…" : "");
        return excerpt.Replace('\n', ' ');
    }

    private static string GetString(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? ""
            : "";

    private static long GetInt(JsonElement element, string name, long fallback) =>
        element.TryGetProperty(name, out var value) && value.TryGetInt64(out var number) ? number : fallback;

    public static ulong NowMs() => (ulong)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
}
