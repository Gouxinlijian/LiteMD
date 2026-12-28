using System;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace LiteMD.Native;

/// <summary>LiteMD Rust 内核的 C ABI 绑定（Windows C# 壳使用）。</summary>
public static class LiteMdNative
{
    public const string LibraryName = "litemd_ffi";

    [DllImport(LibraryName, EntryPoint = "litemd_core_version", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeCoreVersion();

    [DllImport(LibraryName, EntryPoint = "litemd_document_open", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentOpen(IntPtr documentId, IntPtr path, out IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_open_streaming", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentOpenStreaming(IntPtr documentId, IntPtr path, out IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_from_source_streaming", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentFromSourceStreaming(IntPtr documentId, IntPtr source, out IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_from_source", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentFromSource(IntPtr documentId, IntPtr source, out IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_free", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeDocumentFree(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_info_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentInfoJson(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_meta_from_handle_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentMetaFromHandleJson(IntPtr handle, IntPtr path, ulong modifiedAt);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentOutlineJson(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_range_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentOutlineRangeJson(IntPtr handle, uint start, uint count);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_count", CallingConvention = CallingConvention.Cdecl)]
    private static extern uint NativeDocumentOutlineCount(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_section_count", CallingConvention = CallingConvention.Cdecl)]
    private static extern uint NativeDocumentOutlineSectionCount(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_section_range_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentOutlineSectionRangeJson(IntPtr handle, uint start, uint count);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_chapter_number", CallingConvention = CallingConvention.Cdecl)]
    private static extern uint NativeDocumentOutlineChapterNumber(IntPtr handle, uint index);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_section_chapter_number", CallingConvention = CallingConvention.Cdecl)]
    private static extern uint NativeDocumentOutlineSectionChapterNumber(IntPtr handle, uint index);

    [DllImport(LibraryName, EntryPoint = "litemd_document_blocks_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentBlocksJson(IntPtr handle, uint start, uint count);

    [DllImport(LibraryName, EntryPoint = "litemd_document_section_for_block_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentSectionForBlockJson(IntPtr handle, uint blockIndex);

    [DllImport(LibraryName, EntryPoint = "litemd_document_block_for_anchor_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentBlockForAnchorJson(IntPtr handle, IntPtr anchor);

    [DllImport(LibraryName, EntryPoint = "litemd_document_search_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentSearchJson(IntPtr handle, IntPtr query, int caseSensitive);

    [DllImport(LibraryName, EntryPoint = "litemd_document_is_fully_indexed", CallingConvention = CallingConvention.Cdecl)]
    private static extern int NativeDocumentIsFullyIndexed(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_document_search_start", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentSearchStart(
        IntPtr handle,
        IntPtr query,
        int caseSensitive,
        out IntPtr search);

    [DllImport(LibraryName, EntryPoint = "litemd_search_next_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeSearchNextJson(IntPtr search, uint maxResults, uint timeoutMs);

    [DllImport(LibraryName, EntryPoint = "litemd_search_cancel", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeSearchCancel(IntPtr search);

    [DllImport(LibraryName, EntryPoint = "litemd_search_is_done", CallingConvention = CallingConvention.Cdecl)]
    private static extern int NativeSearchIsDone(IntPtr search);

    [DllImport(LibraryName, EntryPoint = "litemd_search_free", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeSearchFree(IntPtr search);

    [DllImport(LibraryName, EntryPoint = "litemd_document_blocks_binary", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentBlocksBinary(
        IntPtr handle,
        uint start,
        uint count,
        out IntPtr data,
        out nuint length);

    [DllImport(LibraryName, EntryPoint = "litemd_document_outline_binary", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeDocumentOutlineBinary(IntPtr handle, out IntPtr data, out nuint length);

    [DllImport(LibraryName, EntryPoint = "litemd_free_buffer", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeFreeBuffer(IntPtr data, nuint length);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_preferences_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStoragePreferencesJson(IntPtr root);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_save_preferences_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageSavePreferencesJson(IntPtr root, IntPtr preferencesJson);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_reading_progress_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageReadingProgressJson(IntPtr root);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_save_reading_progress_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageSaveReadingProgressJson(IntPtr root, IntPtr progressListJson);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_upsert_reading_progress_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageUpsertReadingProgressJson(IntPtr root, IntPtr progressJson);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_remove_reading_progress", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageRemoveReadingProgress(IntPtr root, IntPtr documentId);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_recent_files_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageRecentFilesJson(IntPtr root);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_record_recent", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageRecordRecent(IntPtr root, IntPtr documentId, IntPtr path, IntPtr title, ulong now);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_toggle_recent_pin", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageToggleRecentPin(IntPtr root, IntPtr documentId);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_remove_recent", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageRemoveRecent(IntPtr root, IntPtr documentId);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_bookmarks_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageBookmarksJson(IntPtr root);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_add_bookmark_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageAddBookmarkJson(IntPtr root, IntPtr bookmarkJson);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_remove_bookmark", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageRemoveBookmark(IntPtr root, IntPtr bookmarkId);

    [DllImport(LibraryName, EntryPoint = "litemd_storage_bookmarks_for_document_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeStorageBookmarksForDocumentJson(IntPtr root, IntPtr documentId);

    [DllImport(LibraryName, EntryPoint = "litemd_update_info_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeUpdateInfoJson(IntPtr releaseJson, IntPtr currentVersion, IntPtr platform);

    [DllImport(LibraryName, EntryPoint = "litemd_update_download_start", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeUpdateDownloadStart(
        IntPtr url,
        IntPtr destination,
        IntPtr expectedSha256,
        ulong expectedSize,
        int hasExpectedSize,
        int resume,
        out IntPtr download);

    [DllImport(LibraryName, EntryPoint = "litemd_update_download_status_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeUpdateDownloadStatusJson(IntPtr download);

    [DllImport(LibraryName, EntryPoint = "litemd_update_download_cancel", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeUpdateDownloadCancel(IntPtr download);

    [DllImport(LibraryName, EntryPoint = "litemd_update_download_is_done", CallingConvention = CallingConvention.Cdecl)]
    private static extern int NativeUpdateDownloadIsDone(IntPtr download);

    [DllImport(LibraryName, EntryPoint = "litemd_update_download_free", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeUpdateDownloadFree(IntPtr download);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_new", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutNew(uint blockCount, float defaultHeight, out IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_free", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeLayoutFree(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_info_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutInfoJson(IntPtr handle);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_set_height_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutSetHeightJson(IntPtr handle, uint index, float height);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_set_heights_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutSetHeightsJson(IntPtr handle, uint start, IntPtr heightsJson);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_resize_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutResizeJson(IntPtr handle, uint blockCount);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_visible_range_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutVisibleRangeJson(IntPtr handle, double scrollTop, double viewport);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_block_offset_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutBlockOffsetJson(IntPtr handle, uint index);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_anchor_offset_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutAnchorOffsetJson(IntPtr handle, uint index, double viewport, float ratio);

    [DllImport(LibraryName, EntryPoint = "litemd_layout_block_at_offset_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeLayoutBlockAtOffsetJson(IntPtr handle, double offset);

    [DllImport(LibraryName, EntryPoint = "litemd_free_string", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeFreeString(IntPtr ptr);

    public static string CoreVersion() => Invoke(NativeCoreVersion(), data => data.GetString() ?? string.Empty);

    public static IntPtr DocumentOpen(string documentId, string path)
    {
        using var documentIdPtr = new Utf8String(documentId);
        using var pathPtr = new Utf8String(path);
        return Invoke(NativeDocumentOpen(documentIdPtr.Pointer, pathPtr.Pointer, out var handle), _ => handle);
    }

    /// <summary>渐进式打开：首屏前缀索引立即可用，后台补全；配合 DocumentIsFullyIndexed 轮询。</summary>
    public static IntPtr DocumentOpenStreaming(string documentId, string path)
    {
        using var documentIdPtr = new Utf8String(documentId);
        using var pathPtr = new Utf8String(path);
        return Invoke(NativeDocumentOpenStreaming(documentIdPtr.Pointer, pathPtr.Pointer, out var handle), _ => handle);
    }

    public static IntPtr DocumentFromSourceStreaming(string documentId, string source)
    {
        using var documentIdPtr = new Utf8String(documentId);
        using var sourcePtr = new Utf8String(source);
        return Invoke(NativeDocumentFromSourceStreaming(documentIdPtr.Pointer, sourcePtr.Pointer, out var handle), _ => handle);
    }

    public static IntPtr DocumentFromSource(string documentId, string source)
    {
        using var documentIdPtr = new Utf8String(documentId);
        using var sourcePtr = new Utf8String(source);
        return Invoke(NativeDocumentFromSource(documentIdPtr.Pointer, sourcePtr.Pointer, out var handle), _ => handle);
    }

    public static void DocumentFree(IntPtr handle) => NativeDocumentFree(handle);

    public static string DocumentInfoJson(IntPtr handle) => Invoke(NativeDocumentInfoJson(handle), data => data.GetRawText());

    public static string DocumentMetaFromHandleJson(IntPtr handle, string path, ulong modifiedAt)
    {
        using var pathPtr = new Utf8String(path);
        return Invoke(NativeDocumentMetaFromHandleJson(handle, pathPtr.Pointer, modifiedAt), data => data.GetRawText());
    }

    public static bool DocumentIsFullyIndexed(IntPtr handle) => NativeDocumentIsFullyIndexed(handle) != 0;

    public static string DocumentOutlineJson(IntPtr handle) => Invoke(NativeDocumentOutlineJson(handle), data => data.GetRawText());

    public static string DocumentOutlineRangeJson(IntPtr handle, uint start, uint count) =>
        Invoke(NativeDocumentOutlineRangeJson(handle, start, count), data => data.GetRawText());

    public static uint DocumentOutlineCount(IntPtr handle) => NativeDocumentOutlineCount(handle);

    public static uint DocumentOutlineSectionCount(IntPtr handle) => NativeDocumentOutlineSectionCount(handle);

    public static string DocumentOutlineSectionRangeJson(IntPtr handle, uint start, uint count) =>
        Invoke(NativeDocumentOutlineSectionRangeJson(handle, start, count), data => data.GetRawText());

    public static uint DocumentOutlineChapterNumber(IntPtr handle, uint index) =>
        NativeDocumentOutlineChapterNumber(handle, index);

    public static uint DocumentOutlineSectionChapterNumber(IntPtr handle, uint index) =>
        NativeDocumentOutlineSectionChapterNumber(handle, index);

    public static string DocumentBlocksJson(IntPtr handle, uint start, uint count) =>
        Invoke(NativeDocumentBlocksJson(handle, start, count), data => data.GetRawText());

    public static string DocumentSectionForBlockJson(IntPtr handle, uint blockIndex) =>
        Invoke(NativeDocumentSectionForBlockJson(handle, blockIndex), data => data.GetRawText());

    public static string DocumentBlockForAnchorJson(IntPtr handle, string anchor)
    {
        using var anchorPtr = new Utf8String(anchor);
        return Invoke(NativeDocumentBlockForAnchorJson(handle, anchorPtr.Pointer), data => data.GetRawText());
    }

    public static string DocumentSearchJson(IntPtr handle, string query, bool caseSensitive)
    {
        using var queryPtr = new Utf8String(query);
        return Invoke(NativeDocumentSearchJson(handle, queryPtr.Pointer, caseSensitive ? 1 : 0), data => data.GetRawText());
    }

    /// <summary>启动可取消的增量搜索；调用方负责用 SearchFree 释放句柄。</summary>
    public static IntPtr DocumentSearchStart(IntPtr handle, string query, bool caseSensitive)
    {
        using var queryPtr = new Utf8String(query);
        return Invoke(
            NativeDocumentSearchStart(handle, queryPtr.Pointer, caseSensitive ? 1 : 0, out var search),
            _ => search);
    }

    public static string SearchNextJson(IntPtr search, uint maxResults, uint timeoutMs)
    {
        return Invoke(NativeSearchNextJson(search, maxResults, timeoutMs), data => data.GetRawText());
    }

    public static void SearchCancel(IntPtr search)
    {
        NativeSearchCancel(search);
    }

    public static bool SearchIsDone(IntPtr search)
    {
        return NativeSearchIsDone(search) != 0;
    }

    public static void SearchFree(IntPtr search)
    {
        NativeSearchFree(search);
    }

    /// <summary>热路径二进制块列表（LMD2 协议）：不经过 JSON，调用方负责解码。</summary>
    public static byte[] DocumentBlocksBinary(IntPtr handle, uint start, uint count)
    {
        var error = NativeDocumentBlocksBinary(handle, start, count, out var data, out var length);
        return InvokeBinary(error, data, length);
    }

    /// <summary>热路径二进制大纲（LMD2 协议）。</summary>
    public static byte[] DocumentOutlineBinary(IntPtr handle)
    {
        var error = NativeDocumentOutlineBinary(handle, out var data, out var length);
        return InvokeBinary(error, data, length);
    }

    /// <summary>创建布局句柄；调用方负责用 LayoutFree 释放。</summary>
    public static IntPtr LayoutNew(uint blockCount, float defaultHeight)
    {
        return Invoke(NativeLayoutNew(blockCount, defaultHeight, out var handle), _ => handle);
    }

    public static void LayoutFree(IntPtr handle) => NativeLayoutFree(handle);

    public static string LayoutInfoJson(IntPtr handle) =>
        Invoke(NativeLayoutInfoJson(handle), data => data.GetRawText());

    public static void LayoutSetHeight(IntPtr handle, uint index, float height) =>
        Invoke(NativeLayoutSetHeightJson(handle, index, height), _ => string.Empty);

    public static void LayoutSetHeights(IntPtr handle, uint start, float[] heights)
    {
        using var heightsPtr = new Utf8String(JsonSerializer.Serialize(heights));
        Invoke(NativeLayoutSetHeightsJson(handle, start, heightsPtr.Pointer), _ => string.Empty);
    }

    public static void LayoutResize(IntPtr handle, uint blockCount) =>
        Invoke(NativeLayoutResizeJson(handle, blockCount), _ => string.Empty);

    public static string LayoutVisibleRangeJson(IntPtr handle, double scrollTop, double viewport) =>
        Invoke(NativeLayoutVisibleRangeJson(handle, scrollTop, viewport), data => data.GetRawText());

    public static string LayoutBlockOffsetJson(IntPtr handle, uint index) =>
        Invoke(NativeLayoutBlockOffsetJson(handle, index), data => data.GetRawText());

    public static string LayoutAnchorOffsetJson(IntPtr handle, uint index, double viewport, float ratio) =>
        Invoke(NativeLayoutAnchorOffsetJson(handle, index, viewport, ratio), data => data.GetRawText());

    public static string LayoutBlockAtOffsetJson(IntPtr handle, double offset) =>
        Invoke(NativeLayoutBlockAtOffsetJson(handle, offset), data => data.GetRawText());

    public static string StoragePreferencesJson(string root)
    {
        using var rootPtr = new Utf8String(root);
        return Invoke(NativeStoragePreferencesJson(rootPtr.Pointer), data => data.GetRawText());
    }

    public static void StorageSavePreferencesJson(string root, string preferencesJson)
    {
        using var rootPtr = new Utf8String(root);
        using var preferencesJsonPtr = new Utf8String(preferencesJson);
        Invoke(NativeStorageSavePreferencesJson(rootPtr.Pointer, preferencesJsonPtr.Pointer), _ => string.Empty);
    }

    public static string StorageReadingProgressJson(string root)
    {
        using var rootPtr = new Utf8String(root);
        return Invoke(NativeStorageReadingProgressJson(rootPtr.Pointer), data => data.GetRawText());
    }

    public static void StorageSaveReadingProgressJson(string root, string progressListJson)
    {
        using var rootPtr = new Utf8String(root);
        using var progressListJsonPtr = new Utf8String(progressListJson);
        Invoke(NativeStorageSaveReadingProgressJson(rootPtr.Pointer, progressListJsonPtr.Pointer), _ => string.Empty);
    }

    public static string StorageUpsertReadingProgressJson(string root, string progressJson)
    {
        using var rootPtr = new Utf8String(root);
        using var progressJsonPtr = new Utf8String(progressJson);
        return Invoke(NativeStorageUpsertReadingProgressJson(rootPtr.Pointer, progressJsonPtr.Pointer), data => data.GetRawText());
    }

    public static bool StorageRemoveReadingProgress(string root, string documentId)
    {
        using var rootPtr = new Utf8String(root);
        using var documentIdPtr = new Utf8String(documentId);
        return Invoke(NativeStorageRemoveReadingProgress(rootPtr.Pointer, documentIdPtr.Pointer), data => data.GetBoolean());
    }

    public static string StorageRecentFilesJson(string root)
    {
        using var rootPtr = new Utf8String(root);
        return Invoke(NativeStorageRecentFilesJson(rootPtr.Pointer), data => data.GetRawText());
    }

    public static string StorageRecordRecent(string root, string documentId, string path, string title, ulong now)
    {
        using var rootPtr = new Utf8String(root);
        using var documentIdPtr = new Utf8String(documentId);
        using var pathPtr = new Utf8String(path);
        using var titlePtr = new Utf8String(title);
        return Invoke(NativeStorageRecordRecent(rootPtr.Pointer, documentIdPtr.Pointer, pathPtr.Pointer, titlePtr.Pointer, now), data => data.GetRawText());
    }

    public static bool? StorageToggleRecentPin(string root, string documentId)
    {
        using var rootPtr = new Utf8String(root);
        using var documentIdPtr = new Utf8String(documentId);
        return Invoke(NativeStorageToggleRecentPin(rootPtr.Pointer, documentIdPtr.Pointer), data => data.ValueKind switch
        {
            JsonValueKind.True => true,
            JsonValueKind.False => false,
            _ => (bool?)null,
        });
    }

    public static bool StorageRemoveRecent(string root, string documentId)
    {
        using var rootPtr = new Utf8String(root);
        using var documentIdPtr = new Utf8String(documentId);
        return Invoke(NativeStorageRemoveRecent(rootPtr.Pointer, documentIdPtr.Pointer), data => data.GetBoolean());
    }

    public static string StorageBookmarksJson(string root)
    {
        using var rootPtr = new Utf8String(root);
        return Invoke(NativeStorageBookmarksJson(rootPtr.Pointer), data => data.GetRawText());
    }

    public static string StorageAddBookmarkJson(string root, string bookmarkJson)
    {
        using var rootPtr = new Utf8String(root);
        using var bookmarkJsonPtr = new Utf8String(bookmarkJson);
        return Invoke(NativeStorageAddBookmarkJson(rootPtr.Pointer, bookmarkJsonPtr.Pointer), data => data.GetRawText());
    }

    public static bool StorageRemoveBookmark(string root, string bookmarkId)
    {
        using var rootPtr = new Utf8String(root);
        using var bookmarkIdPtr = new Utf8String(bookmarkId);
        return Invoke(NativeStorageRemoveBookmark(rootPtr.Pointer, bookmarkIdPtr.Pointer), data => data.GetBoolean());
    }

    public static string StorageBookmarksForDocumentJson(string root, string documentId)
    {
        using var rootPtr = new Utf8String(root);
        using var documentIdPtr = new Utf8String(documentId);
        return Invoke(NativeStorageBookmarksForDocumentJson(rootPtr.Pointer, documentIdPtr.Pointer), data => data.GetRawText());
    }

    public static string UpdateInfoJson(string releaseJson, string currentVersion, string platform)
    {
        using var releaseJsonPtr = new Utf8String(releaseJson);
        using var currentVersionPtr = new Utf8String(currentVersion);
        using var platformPtr = new Utf8String(platform);
        return Invoke(
            NativeUpdateInfoJson(releaseJsonPtr.Pointer, currentVersionPtr.Pointer, platformPtr.Pointer),
            data => data.GetRawText());
    }

    /// <summary>启动 Rust 内核的更新下载；调用方负责用 UpdateDownloadFree 释放句柄。</summary>
    public static IntPtr UpdateDownloadStart(
        string url,
        string destination,
        string? expectedSha256,
        ulong? expectedSize,
        bool resume)
    {
        using var urlPtr = new Utf8String(url);
        using var destinationPtr = new Utf8String(destination);
        using var shaPtr = expectedSha256 is null ? null : new Utf8String(expectedSha256);
        return Invoke(
            NativeUpdateDownloadStart(
                urlPtr.Pointer,
                destinationPtr.Pointer,
                shaPtr?.Pointer ?? IntPtr.Zero,
                expectedSize ?? 0,
                expectedSize.HasValue ? 1 : 0,
                resume ? 1 : 0,
                out var download),
            _ => download);
    }

    public static string UpdateDownloadStatusJson(IntPtr download)
    {
        return Invoke(NativeUpdateDownloadStatusJson(download), data => data.GetRawText());
    }

    public static void UpdateDownloadCancel(IntPtr download)
    {
        NativeUpdateDownloadCancel(download);
    }

    public static bool UpdateDownloadIsDone(IntPtr download)
    {
        return NativeUpdateDownloadIsDone(download) != 0;
    }

    public static void UpdateDownloadFree(IntPtr download)
    {
        NativeUpdateDownloadFree(download);
    }

    private static T Invoke<T>(IntPtr result, Func<JsonElement, T> projection)
    {
        if (result == IntPtr.Zero)
        {
            throw new InvalidOperationException("native call returned null");
        }
        try
        {
            var envelope = Marshal.PtrToStringUTF8(result)
                ?? throw new InvalidOperationException("native call returned invalid UTF-8");
            using var document = JsonDocument.Parse(envelope);
            var root = document.RootElement;
            if (!root.GetProperty("ok").GetBoolean())
            {
                throw new InvalidOperationException(
                    root.GetProperty("error").GetString() ?? "native call failed");
            }
            return projection(root.GetProperty("data"));
        }
        finally
        {
            NativeFreeString(result);
        }
    }

    private static byte[] InvokeBinary(IntPtr error, IntPtr data, nuint length)
    {
        if (error != IntPtr.Zero)
        {
            try
            {
                var envelope = Marshal.PtrToStringUTF8(error) ?? "native call failed";
                using var document = JsonDocument.Parse(envelope);
                if (document.RootElement.TryGetProperty("error", out var errorElement)
                    && errorElement.GetString() is { } message)
                {
                    throw new InvalidOperationException(message);
                }
                throw new InvalidOperationException(envelope);
            }
            finally
            {
                NativeFreeString(error);
            }
        }
        if (data == IntPtr.Zero || length == 0)
        {
            return Array.Empty<byte>();
        }
        if (length > (nuint)int.MaxValue)
        {
            NativeFreeBuffer(data, length);
            throw new InvalidOperationException("native binary payload too large");
        }
        try
        {
            var bytes = new byte[(int)length];
            Marshal.Copy(data, bytes, 0, bytes.Length);
            return bytes;
        }
        finally
        {
            NativeFreeBuffer(data, length);
        }
    }

    private sealed class Utf8String : IDisposable
    {
        public IntPtr Pointer { get; }

        public Utf8String(string value)
        {
            Pointer = Marshal.StringToCoTaskMemUTF8(value);
        }

        public void Dispose()
        {
            Marshal.FreeCoTaskMem(Pointer);
        }
    }
}
