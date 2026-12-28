using System.Runtime.InteropServices;
using System.Text.Json;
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
var documentJson = LiteMdNative.ParseMarkdownJson(
    "smoke",
    "# 标题\n\nHello **world**\n\n- [x] done\n");

using var document = JsonDocument.Parse(documentJson);
var root = document.RootElement;
if (root.GetProperty("outline")[0].GetProperty("anchor").GetString() != "标题")
{
    throw new InvalidOperationException("unexpected heading anchor");
}
if (!documentJson.Contains("\"strong\""))
{
    throw new InvalidOperationException("missing strong inline");
}

var blocksJson = LiteMdNative.RenderBlocksJson(documentJson, 0, 1);
using var blocks = JsonDocument.Parse(blocksJson);
if (blocks.RootElement[0].GetProperty("type").GetString() != "heading")
{
    throw new InvalidOperationException("unexpected first block type");
}

Console.WriteLine($"LiteMD C# P/Invoke smoke OK (core {version})");
return 0;
