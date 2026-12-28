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

    [DllImport(LibraryName, EntryPoint = "litemd_parse_markdown_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeParseMarkdownJson(IntPtr documentId, IntPtr source);

    [DllImport(LibraryName, EntryPoint = "litemd_render_blocks_json", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr NativeRenderBlocksJson(IntPtr documentJson, uint start, uint count);

    [DllImport(LibraryName, EntryPoint = "litemd_free_string", CallingConvention = CallingConvention.Cdecl)]
    private static extern void NativeFreeString(IntPtr ptr);

    public static string CoreVersion() => Invoke(NativeCoreVersion(), expectString: true);

    public static string ParseMarkdownJson(string documentId, string source)
    {
        var documentIdPtr = Marshal.StringToCoTaskMemUTF8(documentId);
        var sourcePtr = Marshal.StringToCoTaskMemUTF8(source);
        try
        {
            return Invoke(NativeParseMarkdownJson(documentIdPtr, sourcePtr), expectString: false);
        }
        finally
        {
            Marshal.FreeCoTaskMem(documentIdPtr);
            Marshal.FreeCoTaskMem(sourcePtr);
        }
    }

    public static string RenderBlocksJson(string documentJson, uint start, uint count)
    {
        var documentJsonPtr = Marshal.StringToCoTaskMemUTF8(documentJson);
        try
        {
            return Invoke(NativeRenderBlocksJson(documentJsonPtr, start, count), expectString: false);
        }
        finally
        {
            Marshal.FreeCoTaskMem(documentJsonPtr);
        }
    }

    private static string Invoke(IntPtr result, bool expectString)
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
            var data = root.GetProperty("data");
            return expectString ? data.GetString() ?? string.Empty : data.GetRawText();
        }
        finally
        {
            NativeFreeString(result);
        }
    }
}
