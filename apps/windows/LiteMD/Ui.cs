using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Text;
using Windows.UI.Text;

namespace LiteMD;

public static class Ui
{
    public const string SansFamily = "Segoe UI Variable Text";
    public const string SerifFamily = "Source Han Serif SC";
    public const string MonoFamily = "Cascadia Mono";

    public static FontFamily Sans => new(SansFamily);
    public static FontFamily Serif => new(SerifFamily);
    public static FontFamily Mono => new(MonoFamily);

    public static SolidColorBrush Brush(Windows.UI.Color color) => new(color);

    public static TextBlock Text(
        string text,
        double size,
        Windows.UI.Color color,
        bool semibold = false,
        bool serif = false,
        double lineHeight = 0,
        bool wrap = true)
    {
        var block = new TextBlock
        {
            Text = text,
            FontSize = size,
            Foreground = Brush(color),
            FontFamily = serif ? Serif : Sans,
            TextWrapping = wrap ? TextWrapping.Wrap : TextWrapping.NoWrap,
            TextTrimming = wrap ? TextTrimming.None : TextTrimming.CharacterEllipsis,
            IsTextSelectionEnabled = true,
        };
        if (semibold) block.FontWeight = FontWeights.SemiBold;
        if (lineHeight > 0) block.LineHeight = lineHeight;
        return block;
    }

    public static Border Card(UIElement child, Palette p, Thickness? padding = null, double radius = 10, bool surface = true) =>
        new()
        {
            Background = Brush(surface ? p.Surface : Windows.UI.Color.FromArgb(0, 0, 0, 0)),
            BorderBrush = Brush(p.Line),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(radius),
            Padding = padding ?? new Thickness(16),
            Child = child,
        };

    public static Button IconButton(
        string glyph,
        string tooltip,
        Action click,
        Windows.UI.Color foreground,
        Windows.UI.Color? background = null,
        double fontSize = 17,
        double width = 32,
        double height = 32)
    {
        var button = new Button
        {
            Content = new FontIcon { Glyph = glyph, FontSize = fontSize },
            Foreground = Brush(foreground),
            Background = background is { } bg ? Brush(bg) : Brush(Windows.UI.Color.FromArgb(0, 0, 0, 0)),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(0),
            Width = width,
            Height = height,
            MinWidth = 0,
            MinHeight = 0,
            CornerRadius = new CornerRadius(7),
            HorizontalContentAlignment = HorizontalAlignment.Center,
            VerticalContentAlignment = VerticalAlignment.Center,
        };
        button.Click += (_, _) => click();
        ToolTipService.SetToolTip(button, tooltip);
        return button;
    }

    public static Button TextButton(
        string text,
        Action click,
        Windows.UI.Color foreground,
        Windows.UI.Color background,
        Windows.UI.Color border,
        double fontSize = 14,
        double height = 36,
        double paddingX = 14)
    {
        var button = new Button
        {
            Content = new TextBlock { Text = text, FontSize = fontSize, Foreground = Brush(foreground) },
            Foreground = Brush(foreground),
            Background = Brush(background),
            BorderBrush = Brush(border),
            BorderThickness = new Thickness(1),
            Padding = new Thickness(paddingX, 0, paddingX, 0),
            Height = height,
            MinHeight = 0,
            CornerRadius = new CornerRadius(8),
            HorizontalContentAlignment = HorizontalAlignment.Center,
            VerticalContentAlignment = VerticalAlignment.Center,
        };
        button.Click += (_, _) => click();
        return button;
    }

    public static Button PrimaryButton(string text, Action click, Palette p) =>
        TextButton(text, click, p.PrimaryInk, p.Primary, p.Primary);

    public static Border Pill(string text, Palette p, bool active = false)
    {
        return new Border
        {
            Background = Brush(active ? p.Primary : p.Surface2),
            CornerRadius = new CornerRadius(999),
            Padding = new Thickness(10, 4, 10, 4),
            Child = new TextBlock
            {
                Text = text,
                FontSize = 12,
                Foreground = Brush(active ? p.PrimaryInk : p.Muted),
                FontFamily = Sans,
            },
        };
    }

    public static Border Divider(Palette p) => new()
    {
        Height = 1,
        Background = Brush(p.Line),
        HorizontalAlignment = HorizontalAlignment.Stretch,
    };

    public static StackPanel Row(double spacing = 8, params UIElement[] children)
    {
        var panel = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = spacing,
            VerticalAlignment = VerticalAlignment.Center,
        };
        foreach (var child in children) panel.Children.Add(child);
        return panel;
    }

    public static StackPanel Column(double spacing = 8, params UIElement[] children)
    {
        var panel = new StackPanel { Orientation = Orientation.Vertical, Spacing = spacing };
        foreach (var child in children) panel.Children.Add(child);
        return panel;
    }

    public static void SetTooltip(DependencyObject element, string text) =>
        ToolTipService.SetToolTip(element, text);
}
