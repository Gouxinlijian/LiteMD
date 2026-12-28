using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.System;
using Windows.UI.Text;
using Microsoft.UI.Text;

namespace LiteMD;

/// <summary>将 Rust 内核输出的 RenderDocument.blocks 转换为 WinUI 元素。</summary>
public static class MarkdownRenderer
{
    /// <summary>页面内链接回调：`#anchor` 交给宿主滚动到对应标题，其余链接照常打开。</summary>
    public static Action<string>? LinkHandler { get; set; }

    private static readonly Regex CodeToken = new(
        @"(//.*$|#.*$)|(""[^""\n]*""|'[^'\n]*'|`[^`\n]*`)|(\b(fn|let|mut|if|else|match|return|pub|struct|impl|for|while|const|var|fun|val|class|def|import|from|use|true|false|None|Some|async|await|new|type|interface|enum|function)\b)",
        RegexOptions.Compiled | RegexOptions.Multiline);

    public static List<UIElement> RenderBlocks(
        IReadOnlyList<JsonElement> blocks,
        Palette p,
        Prefs prefs,
        Dictionary<string, FrameworkElement> anchors,
        double contentWidth,
        string? baseDirectory = null)
    {
        var elements = new List<UIElement>();
        foreach (var block in blocks)
        {
            var element = RenderBlock(block, p, prefs, anchors, contentWidth, baseDirectory);
            if (element is not null) elements.Add(element);
        }
        return elements;
    }

    public static UIElement? RenderBlock(
        JsonElement block,
        Palette p,
        Prefs prefs,
        Dictionary<string, FrameworkElement> anchors,
        double contentWidth,
        string? baseDirectory)
    {
        var type = Str(block, "type");
        switch (type)
        {
            case "heading":
                return RenderHeading(block, p, prefs, anchors);
            case "paragraph":
                return RenderParagraph(block, p, prefs, contentWidth, baseDirectory);
            case "code_block":
                return RenderCodeBlock(block, p, prefs);
            case "list":
                return RenderList(block, p, prefs, anchors, contentWidth, baseDirectory);
            case "block_quote":
                return RenderBlockQuote(block, p, prefs, anchors, contentWidth, baseDirectory);
            case "table":
                return RenderTable(block, p, prefs);
            case "html":
                return new TextBlock
                {
                    Text = Str(block, "html"),
                    FontSize = prefs.FontSize,
                    Foreground = Ui.Brush(p.Muted),
                    FontFamily = Ui.Mono,
                    TextWrapping = TextWrapping.Wrap,
                    Margin = new Thickness(0, 6, 0, 10),
                };
            case "rule":
                return new Border
                {
                    Height = 1,
                    Background = Ui.Brush(p.ReadingRule),
                    Margin = new Thickness(0, 22, 0, 22),
                };
            default:
                return null;
        }
    }

    private static UIElement RenderHeading(
        JsonElement block,
        Palette p,
        Prefs prefs,
        Dictionary<string, FrameworkElement> anchors)
    {
        var level = Math.Clamp(Int(block, "level", 1), 1, 6);
        var size = level switch { 1 => 31.0, 2 => 22.0, 3 => 17.5, 4 => 15.5, 5 => 14.0, _ => 13.5 };
        var top = level == 1 ? 0.0 : level == 2 ? 34.0 : 24.0;
        var bottom = level <= 2 ? 12.0 : 8.0;
        var heading = BuildInlines(block, p, prefs.FontSize, size, Ui.Serif, FontWeights.SemiBold, p.ReadingInk);
        heading.Margin = new Thickness(0, top, 0, bottom);
        var anchor = Str(block, "anchor");
        if (!string.IsNullOrEmpty(anchor)) anchors[anchor] = heading;
        return heading;
    }

    private static UIElement RenderParagraph(
        JsonElement block,
        Palette p,
        Prefs prefs,
        double contentWidth,
        string? baseDirectory,
        double bottomMargin = 14)
    {
        if (block.TryGetProperty("inlines", out var inlines) &&
            inlines.ValueKind == JsonValueKind.Array &&
            inlines.EnumerateArray().Any(inline => Str(inline, "type") == "image"))
        {
            return RenderParagraphWithImages(block, inlines, p, prefs, contentWidth, baseDirectory, bottomMargin);
        }
        var paragraph = BuildInlines(block, p, prefs.FontSize, prefs.FontSize, Ui.Serif, FontWeights.Normal, p.ReadingInk);
        paragraph.LineHeight = Math.Max(prefs.FontSize * 1.4, prefs.FontSize * prefs.LineHeight);
        paragraph.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        paragraph.TextAlignment = TextAlignment.Left;
        paragraph.Margin = new Thickness(0, 0, 0, bottomMargin);
        paragraph.MaxWidth = contentWidth;
        return paragraph;
    }

    private static UIElement RenderParagraphWithImages(
        JsonElement block,
        JsonElement inlines,
        Palette p,
        Prefs prefs,
        double contentWidth,
        string? baseDirectory,
        double bottomMargin)
    {
        var panel = new StackPanel
        {
            Spacing = 8,
            Margin = new Thickness(0, 0, 0, bottomMargin),
            MaxWidth = contentWidth,
        };
        var segment = new List<JsonElement>();
        void FlushText()
        {
            if (segment.Count == 0) return;
            var text = BuildInlines(segment, p, prefs.FontSize, prefs.FontSize, Ui.Serif, FontWeights.Normal, p.ReadingInk);
            text.LineHeight = Math.Max(prefs.FontSize * 1.4, prefs.FontSize * prefs.LineHeight);
            text.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
            text.TextAlignment = TextAlignment.Left;
            text.MaxWidth = contentWidth;
            panel.Children.Add(text);
            segment.Clear();
        }
        foreach (var inline in inlines.EnumerateArray())
        {
            if (Str(inline, "type") == "image")
            {
                FlushText();
                panel.Children.Add(RenderImage(inline, p, baseDirectory, contentWidth));
            }
            else
            {
                segment.Add(inline.Clone());
            }
        }
        FlushText();
        return panel;
    }

    private static UIElement RenderImage(
        JsonElement inline,
        Palette p,
        string? baseDirectory,
        double maxWidth)
    {
        var url = Str(inline, "url");
        var alt = Str(inline, "alt");
        var panel = new StackPanel
        {
            Spacing = 6,
            Margin = new Thickness(0, 4, 0, 4),
            HorizontalAlignment = HorizontalAlignment.Left,
            MaxWidth = maxWidth,
        };
        var image = new Image
        {
            Stretch = Stretch.Uniform,
            HorizontalAlignment = HorizontalAlignment.Left,
            MaxWidth = maxWidth,
            MaxHeight = 560,
            Visibility = Visibility.Collapsed,
        };
        var fallback = new TextBlock
        {
            Text = Loc.T("图片加载中…"),
            FontSize = 12,
            Foreground = Ui.Brush(p.Muted),
            TextWrapping = TextWrapping.Wrap,
            FontStyle = FontStyle.Italic,
        };
        panel.Children.Add(image);
        panel.Children.Add(fallback);
        if (!string.IsNullOrWhiteSpace(alt))
        {
            panel.Children.Add(new TextBlock
            {
                Text = alt,
                FontSize = 12,
                Foreground = Ui.Brush(p.Muted),
                TextWrapping = TextWrapping.Wrap,
            });
        }
        var uri = ResolveImageUri(url, baseDirectory);
        if (uri is null)
        {
            fallback.Text = string.IsNullOrWhiteSpace(alt) ? Loc.T("[图片]") : Loc.F("[图片：{0}]", alt);
            return panel;
        }
        try
        {
            var bitmap = new BitmapImage
            {
                DecodePixelWidth = (int)Math.Min(1600, Math.Max(720, maxWidth * 1.5)),
                UriSource = uri,
            };
            bitmap.ImageOpened += (_, _) =>
            {
                fallback.Visibility = Visibility.Collapsed;
                image.Visibility = Visibility.Visible;
            };
            bitmap.ImageFailed += (_, _) =>
            {
                fallback.Text = string.IsNullOrWhiteSpace(alt) ? Loc.T("[图片加载失败]") : Loc.F("[图片：{0}]", alt);
            };
            image.Source = bitmap;
        }
        catch
        {
            fallback.Text = string.IsNullOrWhiteSpace(alt) ? Loc.T("[图片加载失败]") : Loc.F("[图片：{0}]", alt);
        }
        return panel;
    }

    private static Uri? ResolveImageUri(string rawUrl, string? baseDirectory)
    {
        var url = rawUrl.Trim();
        if (string.IsNullOrEmpty(url)) return null;
        if (System.Uri.TryCreate(url, UriKind.Absolute, out var absolute))
        {
            var scheme = absolute.Scheme.ToLowerInvariant();
            if (scheme is "http" or "https" or "file") return absolute;
            return null;
        }
        var decoded = System.Uri.UnescapeDataString(url);
        if (System.IO.Path.IsPathRooted(decoded)) return new Uri(decoded);
        if (string.IsNullOrEmpty(baseDirectory)) return null;
        try
        {
            var fullPath = System.IO.Path.GetFullPath(System.IO.Path.Combine(baseDirectory, decoded));
            if (!System.IO.File.Exists(fullPath)) return null;
            return new Uri(fullPath);
        }
        catch
        {
            return null;
        }
    }

    private static UIElement RenderCodeBlock(JsonElement block, Palette p, Prefs prefs)
    {
        var language = Str(block, "language");
        var code = Str(block, "code");
        var codeText = new TextBlock
        {
            FontFamily = Ui.Mono,
            FontSize = 13.5,
            Foreground = Ui.Brush(p.CodeText),
            TextWrapping = TextWrapping.NoWrap,
            IsTextSelectionEnabled = true,
        };
        AddCodeInlines(codeText.Inlines, code, p, prefs.CodeHighlight);

        var inner = new StackPanel { Spacing = 10 };
        if (!string.IsNullOrEmpty(language))
        {
            inner.Children.Add(new TextBlock
            {
                Text = language.ToLowerInvariant(),
                FontFamily = Ui.Mono,
                FontSize = 11,
                Foreground = Ui.Brush(p.CodeMuted),
            });
        }
        var codeScroller = new ScrollViewer
        {
            Content = codeText,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto,
            VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
            Background = Ui.Brush(Windows.UI.Color.FromArgb(0, 0, 0, 0)),
        };
        inner.Children.Add(codeScroller);
        return new Border
        {
            Background = Ui.Brush(p.CodeBg),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(18, 14, 18, 16),
            Margin = new Thickness(0, 8, 0, 18),
            Child = inner,
        };
    }

    private static void AddCodeInlines(InlineCollection target, string code, Palette p, bool highlight)
    {
        if (!highlight)
        {
            target.Add(new Run { Text = code });
            return;
        }
        var cursor = 0;
        foreach (Match match in CodeToken.Matches(code))
        {
            if (match.Index > cursor)
            {
                target.Add(new Run { Text = code[cursor..match.Index], Foreground = Ui.Brush(p.CodeText) });
            }
            var color = match.Groups[1].Success
                ? p.CodeMuted
                : match.Groups[2].Success ? p.CodeString : p.CodeKey;
            target.Add(new Run { Text = match.Value, Foreground = Ui.Brush(color) });
            cursor = match.Index + match.Length;
        }
        if (cursor < code.Length)
        {
            target.Add(new Run { Text = code[cursor..], Foreground = Ui.Brush(p.CodeText) });
        }
    }

    private static UIElement RenderList(
        JsonElement block,
        Palette p,
        Prefs prefs,
        Dictionary<string, FrameworkElement> anchors,
        double contentWidth,
        string? baseDirectory)
    {
        var ordered = Bool(block, "ordered");
        var start = (int)Int(block, "start", 1);
        var panel = new StackPanel { Spacing = 6, Margin = new Thickness(0, 4, 0, 14) };
        if (!block.TryGetProperty("items", out var items) || items.ValueKind != JsonValueKind.Array) return panel;
        var index = start;
        foreach (var item in items.EnumerateArray())
        {
            var marker = ordered ? $"{index}." : "•";
            index++;
            if (item.TryGetProperty("checked", out var checkedProperty) &&
                checkedProperty.ValueKind is JsonValueKind.True or JsonValueKind.False)
            {
                marker = checkedProperty.GetBoolean() ? "☑" : "☐";
            }
            var itemPanel = new StackPanel { Spacing = 4 };
            if (item.TryGetProperty("blocks", out var itemBlocks) && itemBlocks.ValueKind == JsonValueKind.Array)
            {
                foreach (var child in itemBlocks.EnumerateArray())
                {
                    if (string.Equals(Str(child, "type"), "paragraph", StringComparison.Ordinal))
                    {
                        itemPanel.Children.Add(RenderParagraph(child, p, prefs, contentWidth - 30, baseDirectory, 4));
                    }
                    else if (RenderBlock(child, p, prefs, anchors, contentWidth - 30, baseDirectory) is { } rendered)
                    {
                        itemPanel.Children.Add(rendered);
                    }
                }
            }
            var row = new Grid { ColumnSpacing = 6 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(22) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var markerText = new TextBlock
            {
                Text = marker,
                FontFamily = Ui.Serif,
                FontSize = prefs.FontSize,
                Foreground = Ui.Brush(p.Muted),
                TextAlignment = TextAlignment.Right,
                Margin = new Thickness(0, 1, 0, 0),
            };
            Grid.SetColumn(markerText, 0);
            Grid.SetColumn(itemPanel, 1);
            row.Children.Add(markerText);
            row.Children.Add(itemPanel);
            panel.Children.Add(row);
        }
        return panel;
    }

    private static UIElement RenderBlockQuote(
        JsonElement block,
        Palette p,
        Prefs prefs,
        Dictionary<string, FrameworkElement> anchors,
        double contentWidth,
        string? baseDirectory)
    {
        var content = new StackPanel { Spacing = 10 };
        if (block.TryGetProperty("blocks", out var children) && children.ValueKind == JsonValueKind.Array)
        {
            foreach (var child in children.EnumerateArray())
            {
                if (string.Equals(Str(child, "type"), "paragraph", StringComparison.Ordinal))
                {
                    var hasImage = child.TryGetProperty("inlines", out var childInlines) &&
                        childInlines.ValueKind == JsonValueKind.Array &&
                        childInlines.EnumerateArray().Any(inline => Str(inline, "type") == "image");
                    if (hasImage)
                    {
                        content.Children.Add(RenderParagraph(child, p, prefs, contentWidth - 20, baseDirectory, 0));
                    }
                    else
                    {
                        var quote = BuildInlines(child, p, prefs.FontSize, Math.Max(18, prefs.FontSize + 2), Ui.Serif, FontWeights.Normal, p.ReadingInk);
                        quote.LineHeight = Math.Max(27, (prefs.FontSize + 2) * 1.7);
                        quote.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
                        content.Children.Add(quote);
                    }
                }
                else if (RenderBlock(child, p, prefs, anchors, contentWidth - 20, baseDirectory) is { } rendered)
                {
                    content.Children.Add(rendered);
                }
            }
        }
        return new Border
        {
            BorderBrush = Ui.Brush(p.Primary),
            BorderThickness = new Thickness(2, 0, 0, 0),
            Padding = new Thickness(18, 6, 0, 6),
            Margin = new Thickness(0, 14, 0, 22),
            Child = content,
        };
    }

    private static UIElement RenderTable(JsonElement block, Palette p, Prefs prefs)
    {
        var header = new List<List<JsonElement>>();
        var rows = new List<List<List<JsonElement>>>();
        if (block.TryGetProperty("header", out var headerArray) && headerArray.ValueKind == JsonValueKind.Array)
        {
            foreach (var cell in headerArray.EnumerateArray())
            {
                header.Add(cell.EnumerateArray().Select(item => item.Clone()).ToList());
            }
        }
        if (block.TryGetProperty("rows", out var rowsArray) && rowsArray.ValueKind == JsonValueKind.Array)
        {
            foreach (var row in rowsArray.EnumerateArray())
            {
                var cells = new List<List<JsonElement>>();
                foreach (var cell in row.EnumerateArray())
                {
                    cells.Add(cell.EnumerateArray().Select(item => item.Clone()).ToList());
                }
                rows.Add(cells);
            }
        }
        var alignments = new List<string>();
        if (block.TryGetProperty("alignments", out var alignArray) && alignArray.ValueKind == JsonValueKind.Array)
        {
            alignments.AddRange(alignArray.EnumerateArray().Select(item => item.GetString() ?? "none"));
        }
        var maxRowColumns = rows.Count == 0 ? 0 : rows.Max(row => row.Count);
        var columns = Math.Max(header.Count, maxRowColumns);
        if (columns == 0) return new Grid();

        var grid = new Grid();
        for (var c = 0; c < columns; c++)
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        }
        var rowCount = rows.Count + (header.Count > 0 ? 1 : 0);
        for (var r = 0; r < rowCount; r++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        }

        void AddCell(List<JsonElement> inlines, int row, int column, bool isHeader)
        {
            var textBlock = new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Foreground = Ui.Brush(isHeader ? p.Text : p.ReadingInk),
                FontFamily = Ui.Sans,
                FontSize = 13,
                IsTextSelectionEnabled = true,
            };
            if (isHeader) textBlock.FontWeight = FontWeights.SemiBold;
            AddInlines(textBlock.Inlines, inlines, p, 13, p.Primary, FontWeights.Normal);
            var alignment = alignments.Count > column ? alignments[column] : "none";
            textBlock.TextAlignment = alignment switch
            {
                "center" => TextAlignment.Center,
                "right" => TextAlignment.Right,
                _ => TextAlignment.Left,
            };
            var cell = new Border
            {
                Background = isHeader ? Ui.Brush(p.Surface2) : Ui.Brush(Windows.UI.Color.FromArgb(0, 0, 0, 0)),
                BorderBrush = Ui.Brush(p.Line),
                BorderThickness = new Thickness(0, 0, column < columns - 1 ? 1 : 0, row < rowCount - 1 ? 1 : 0),
                Padding = new Thickness(11, 8, 11, 8),
                Child = textBlock,
            };
            Grid.SetRow(cell, row);
            Grid.SetColumn(cell, column);
            grid.Children.Add(cell);
        }

        var currentRow = 0;
        if (header.Count > 0)
        {
            for (var c = 0; c < header.Count; c++) AddCell(header[c], 0, c, true);
            currentRow = 1;
        }
        for (var r = 0; r < rows.Count; r++)
        {
            for (var c = 0; c < rows[r].Count; c++) AddCell(rows[r][c], currentRow + r, c, false);
        }
        return new Border
        {
            BorderBrush = Ui.Brush(p.Line),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8),
            Margin = new Thickness(0, 10, 0, 20),
            Child = grid,
        };
    }

    private static TextBlock BuildInlines(
        JsonElement block,
        Palette p,
        double baseSize,
        double size,
        FontFamily font,
        FontWeight weight,
        Windows.UI.Color color)
    {
        if (block.TryGetProperty("inlines", out var inlines) && inlines.ValueKind == JsonValueKind.Array)
        {
            return BuildInlines(inlines.EnumerateArray(), p, baseSize, size, font, weight, color);
        }
        return new TextBlock
        {
            FontFamily = font,
            FontSize = size,
            FontWeight = weight,
            Foreground = Ui.Brush(color),
            TextWrapping = TextWrapping.Wrap,
            IsTextSelectionEnabled = true,
        };
    }

    private static TextBlock BuildInlines(
        IEnumerable<JsonElement> inlines,
        Palette p,
        double baseSize,
        double size,
        FontFamily font,
        FontWeight weight,
        Windows.UI.Color color)
    {
        var textBlock = new TextBlock
        {
            FontFamily = font,
            FontSize = size,
            FontWeight = weight,
            Foreground = Ui.Brush(color),
            TextWrapping = TextWrapping.Wrap,
            IsTextSelectionEnabled = true,
        };
        AddInlines(textBlock.Inlines, inlines, p, baseSize, color, weight);
        return textBlock;
    }

    public static void AddInlines(
        InlineCollection target,
        IEnumerable<JsonElement> inlines,
        Palette p,
        double baseSize,
        Windows.UI.Color color,
        FontWeight weight)
    {
        foreach (var inline in inlines)
        {
            switch (Str(inline, "type"))
            {
                case "text":
                    target.Add(new Run { Text = Str(inline, "text"), Foreground = Ui.Brush(color), FontWeight = weight });
                    break;
                case "code":
                    target.Add(new Run
                    {
                        Text = Str(inline, "text"),
                        Foreground = Ui.Brush(p.PrimaryStrong),
                        FontFamily = Ui.Mono,
                        FontSize = Math.Max(11, baseSize - 1),
                    });
                    break;
                case "strong":
                case "emphasis":
                case "strikethrough":
                case "link":
                    var children = inline.TryGetProperty("children", out var childArray)
                        ? childArray.EnumerateArray().Select(item => item.Clone()).ToList()
                        : [];
                    if (Str(inline, "type") == "link")
                    {
                        var url = Str(inline, "url");
                        var hyperlink = new Hyperlink { Foreground = Ui.Brush(p.Primary) };
                        hyperlink.Click += (_, _) =>
                        {
                            if (url.StartsWith("#"))
                            {
                                LinkHandler?.Invoke(url[1..]);
                            }
                            else if (Uri.TryCreate(url, UriKind.Absolute, out var uri))
                            {
                                _ = Launcher.LaunchUriAsync(uri);
                            }
                        };
                        var children2 = inline.TryGetProperty("children", out var childArray2) && childArray2.ValueKind == JsonValueKind.Array
                            ? childArray2
                            : default;
                        if (children2.ValueKind == JsonValueKind.Array)
                        {
                            AddInlines(hyperlink.Inlines, children2.EnumerateArray(), p, baseSize, p.Primary, weight);
                        }
                        target.Add(hyperlink);
                    }
                    else
                    {
                        var span = new Span
                        {
                            FontWeight = Str(inline, "type") == "strong" ? FontWeights.SemiBold : weight,
                            Foreground = Ui.Brush(color),
                        };
                        if (Str(inline, "type") == "emphasis") span.FontStyle = FontStyle.Italic;
                        if (Str(inline, "type") == "strikethrough") span.TextDecorations = TextDecorations.Strikethrough;
                        AddInlines(span.Inlines, children, p, baseSize, color, span.FontWeight);
                        target.Add(span);
                    }
                    break;
                case "image":
                    target.Add(new Run
                    {
                        Text = string.IsNullOrEmpty(Str(inline, "alt")) ? Loc.T("[图片]") : Loc.F("[图片：{0}]", Str(inline, "alt")),
                        Foreground = Ui.Brush(p.Muted),
                        FontStyle = FontStyle.Italic,
                    });
                    break;
                case "soft_break":
                case "hard_break":
                    target.Add(new LineBreak());
                    break;
                case "html":
                    target.Add(new Run { Text = Str(inline, "html"), Foreground = Ui.Brush(p.Muted) });
                    break;
            }
        }
    }

    private static string Str(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? ""
            : "";

    private static long Int(JsonElement element, string name, long fallback) =>
        element.TryGetProperty(name, out var value) && value.TryGetInt64(out var number) ? number : fallback;

    private static bool Bool(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.True;
}
