using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace LiteMD;

/// <summary>纸墨与朱印配色，与 design/litemd-desktop/tokens.css 保持一致。</summary>
public sealed class Palette
{
    public bool IsDark { get; private set; }
    public Color Bg { get; private set; }
    public Color Surface { get; private set; }
    public Color Surface2 { get; private set; }
    public Color Text { get; private set; }
    public Color Muted { get; private set; }
    public Color Line { get; private set; }
    public Color Primary { get; private set; }
    public Color PrimaryStrong { get; private set; }
    public Color PrimaryInk { get; private set; }
    public Color PrimarySoft { get; private set; }
    public Color Accent { get; private set; }
    public Color Success { get; private set; }
    public Color Danger { get; private set; }
    public Color ReadingPaper { get; private set; }
    public Color ReadingInk { get; private set; }
    public Color ReadingMuted { get; private set; }
    public Color ReadingRule { get; private set; }
    public Color Hero { get; private set; }
    public Color HeroInk { get; private set; }
    public Color HeroMuted { get; private set; }
    public Color HeroLine { get; private set; }
    public Color HeroAccent { get; private set; }
    public Color CodeBg { get; private set; }
    public Color CodeText { get; private set; }
    public Color CodeMuted { get; private set; }
    public Color CodeKey { get; private set; }
    public Color CodeType { get; private set; }
    public Color CodeString { get; private set; }

    public static readonly Palette Light = new()
    {
        IsDark = false,
        Bg = C("#F3F0E9"),
        Surface = C("#FBF9F4"),
        Surface2 = C("#EAE5DA"),
        Text = C("#23211D"),
        Muted = C("#625A4E"),
        Line = C("#D8D0C1"),
        Primary = C("#B0442C"),
        PrimaryStrong = C("#8E3522"),
        PrimaryInk = C("#FFF7F0"),
        PrimarySoft = C("#F3DED6"),
        Accent = C("#2F5D6F"),
        Success = C("#3C6A48"),
        Danger = C("#A63B2E"),
        ReadingPaper = C("#FBF9F4"),
        ReadingInk = C("#26231E"),
        ReadingMuted = C("#72695C"),
        ReadingRule = C("#E3DCCD"),
        Hero = C("#26221C"),
        HeroInk = C("#F7F1E5"),
        HeroMuted = C("#B9AE9D"),
        HeroLine = C("#453D31"),
        HeroAccent = C("#E0785C"),
        CodeBg = C("#26221C"),
        CodeText = C("#F0E8DA"),
        CodeMuted = C("#A79C8A"),
        CodeKey = C("#E0785C"),
        CodeType = C("#E8C58C"),
        CodeString = C("#A9C4A0"),
    };

    public static readonly Palette Dark = new()
    {
        IsDark = true,
        Bg = C("#171511"),
        Surface = C("#201D18"),
        Surface2 = C("#2A261F"),
        Text = C("#F1EBE0"),
        Muted = C("#ABA193"),
        Line = C("#3E382E"),
        Primary = C("#E0785C"),
        PrimaryStrong = C("#F2A083"),
        PrimaryInk = C("#1E130E"),
        PrimarySoft = C("#3A2820"),
        Accent = C("#8AB4C2"),
        Success = C("#86B18F"),
        Danger = C("#E27D6E"),
        ReadingPaper = C("#1B1813"),
        ReadingInk = C("#EDE7DB"),
        ReadingMuted = C("#A59C8D"),
        ReadingRule = C("#3A342A"),
        Hero = C("#26221C"),
        HeroInk = C("#F7F1E5"),
        HeroMuted = C("#B9AE9D"),
        HeroLine = C("#453D31"),
        HeroAccent = C("#E0785C"),
        CodeBg = C("#26221C"),
        CodeText = C("#F0E8DA"),
        CodeMuted = C("#A79C8A"),
        CodeKey = C("#E0785C"),
        CodeType = C("#E8C58C"),
        CodeString = C("#A9C4A0"),
    };

    public static Palette Resolve(string theme, bool systemDark) => theme switch
    {
        "light" => Light,
        "dark" => Dark,
        _ => systemDark ? Dark : Light,
    };

    private static Color C(string hex)
    {
        var value = Convert.ToUInt32(hex.TrimStart('#'), 16);
        return Color.FromArgb(255, (byte)(value >> 16), (byte)(value >> 8), (byte)value);
    }
}

public static class BrushStore
{
    public static SolidColorBrush B(Color color) => new(color);
    public static SolidColorBrush B(Color color, byte alpha) => new(Color.FromArgb(alpha, color.R, color.G, color.B));
}
