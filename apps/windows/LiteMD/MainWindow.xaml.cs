using System.Text.Json;
using System.Diagnostics;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.System;
using Windows.UI.Text;
using Microsoft.UI.Text;
using WinRT.Interop;
using DispatcherQueueTimer = Microsoft.UI.Dispatching.DispatcherQueueTimer;
using LiteMD.Native;

namespace LiteMD;

/// <summary>Windows 壳主窗口：WinUI 3 原生代码实现，业务数据全部经由 Rust 内核。</summary>
public sealed partial class MainWindow : Window
{
    private readonly LiteMdState _state = new();
    private Palette _palette;
    private Grid _root = new();
    private readonly StackPanel _sidebarBody = new();
    private ScrollViewer? _sidebarScroll;
    private int _tocVisibleStart = -1;
    private int _tocVisibleEnd = -1;
    private int _tocTotal;
    private const double TocRowHeight = 32;
    private readonly ScrollViewer _readerScroll = new();
    private readonly StackPanel _articleHost = new();
    private IntPtr _layout = IntPtr.Zero;
    private int _bodyStart;
    private int _bodyCount;
    private StackPanel? _virtualBody;
    private StackPanel? _virtualContent;
    private Border? _virtualTopSpacer;
    private Border? _virtualBottomSpacer;
    private int _visibleStart = -1;
    private int _visibleEnd = -1;
    private bool _renderingWindow;
    private DispatcherQueueTimer? _indexTimer;
    private UIElement? _documentHeader;
    private string? _titleAnchor;
    private double _contentWidth;
    private string? _baseDirectory;
    private readonly Dictionary<string, FrameworkElement> _anchors = new();
    private readonly Dictionary<string, Button> _tocButtons = new();
    private string _tab = "toc";
    private bool _settingsOpen;
    private string _searchQuery = "";
    private bool _searchOpen;
    private List<SearchResult> _searchResults = [];
    private int _currentResult = -1;
    private string? _currentAnchor;
    private bool _restoring;
    private bool _handlingStateChange;
    private bool _resetScrollOnNextRoot;
    private double _lastScrollSavePercent;
    private long _lastScrollUiMs;
    private string? _lastSavedAnchor;
    private TextBlock? _progressLabel;
    private ProgressBar? _progressBar;
    private TextBlock? _statusRead;
    private StackPanel? _searchResultsPanel;
    private TextBlock? _searchCountLabel;
    private TextBox? _searchBox;
    private CancellationTokenSource? _searchCancellation;
    private int _searchGeneration;
    private bool _searchDone = true;
    private WindowState _windowState = new();
    private DispatcherQueueTimer? _progressTimer;
    private TextBlock? _headerTitleBlock;
    private bool _updateBusy;
    private bool _startupUpdateChecked;

    public MainWindow()
    {
        Title = "LiteMD";
        _state = new LiteMdState();
        Loc.Language = _state.Prefs.Language;
        _palette = Palette.Resolve(_state.Prefs.Theme, IsSystemDark());
        _windowState = LoadWindowState();
        ExtendsContentIntoTitleBar = true;
        try
        {
            AppWindow.Resize(new Windows.Graphics.SizeInt32(
                Math.Clamp(_windowState.Width, 960, 2560),
                Math.Clamp(_windowState.Height, 600, 1600)));
        }
        catch { }
        _state.Changed += OnStateChanged;
        Closed += (_, _) =>
        {
            _indexTimer?.Stop();
            DestroyLayout();
            SaveWindowState();
        };
        MarkdownRenderer.LinkHandler = anchor => ScrollToAnchor(Uri.UnescapeDataString(anchor));
        BuildRoot();
        Title = "LiteMD";

        var args = Environment.GetCommandLineArgs();
        var path = args.Skip(1).FirstOrDefault(IsMarkdownPath);
        if (path is not null && File.Exists(path))
        {
            DispatcherQueue.TryEnqueue(() => OpenFile(path));
        }
        Activated += OnFirstActivatedForUpdates;
    }

    private string UpdateCheckStampPath => Path.Combine(_state.Root, "update_check.txt");

    private void OnFirstActivatedForUpdates(object sender, WindowActivatedEventArgs args)
    {
        if (_startupUpdateChecked) return;
        _startupUpdateChecked = true;
        Activated -= OnFirstActivatedForUpdates;
        if (_state.Prefs.AutoCheckUpdates && ShouldRunDailyUpdateCheck())
        {
            _ = CheckForUpdatesAsync(false);
        }
    }

    private bool ShouldRunDailyUpdateCheck()
    {
        try
        {
            if (!File.Exists(UpdateCheckStampPath)) return true;
            var text = File.ReadAllText(UpdateCheckStampPath).Trim();
            if (!long.TryParse(text, out var millis)) return true;
            var last = DateTimeOffset.FromUnixTimeMilliseconds(millis).ToLocalTime();
            return last.Date < DateTimeOffset.Now.Date;
        }
        catch
        {
            return true;
        }
    }

    private void RecordUpdateCheck()
    {
        try
        {
            File.WriteAllText(UpdateCheckStampPath, DateTimeOffset.UtcNow.ToUnixTimeMilliseconds().ToString());
        }
        catch { }
    }

    private async Task CheckForUpdatesAsync(bool manual)
    {
        if (_updateBusy) return;
        _updateBusy = true;
        try
        {
            var info = await UpdateService.CheckAsync();
            RecordUpdateCheck();
            if (!info.HasUpdate)
            {
                if (manual)
                {
                    await ShowInfoAsync(Loc.T("检查更新"), Loc.F("当前已是最新版本 LiteMD {0}。", info.CurrentVersion));
                }
                return;
            }
            await ShowUpdateDialogAsync(info);
        }
        catch (Exception ex)
        {
            if (manual)
            {
                await ShowInfoAsync(Loc.T("检查更新失败"), Loc.F("无法检查更新：{0}", ex.Message));
            }
        }
        finally
        {
            _updateBusy = false;
        }
    }

    private async Task ShowUpdateDialogAsync(UpdateInfo info)
    {
        if (_root.XamlRoot is null) return;
        var notes = string.IsNullOrWhiteSpace(info.ReleaseNotes)
            ? Loc.T("此次发布没有附加说明。")
            : info.ReleaseNotes.Trim();
        var canDownload = !string.IsNullOrWhiteSpace(info.DownloadUrl);
        var progressPanel = new StackPanel { Spacing = 7, Visibility = Visibility.Collapsed };
        var progressBar = new ProgressBar
        {
            Minimum = 0,
            Maximum = 100,
            Value = 0,
            IsIndeterminate = true,
        };
        var progressText = new TextBlock
        {
            Text = Loc.T("正在下载更新…"),
            FontSize = 12,
            Foreground = BrushStore.B(_palette.Muted),
        };
        progressPanel.Children.Add(progressBar);
        progressPanel.Children.Add(progressText);
        var statusText = new TextBlock
        {
            FontSize = 12,
            TextWrapping = TextWrapping.Wrap,
            Foreground = BrushStore.B(_palette.Danger),
            Visibility = Visibility.Collapsed,
        };
        var body = new StackPanel { Spacing = 12, MaxWidth = 520 };
        body.Children.Add(new TextBlock
        {
            Text = Loc.F("当前版本：{0}", info.CurrentVersion),
            FontSize = 12,
            Foreground = BrushStore.B(_palette.Muted),
        });
        body.Children.Add(new TextBlock
        {
            Text = Loc.T("更新内容"),
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = BrushStore.B(_palette.Muted),
        });
        body.Children.Add(new ScrollViewer
        {
            MaxHeight = 260,
            Content = new TextBlock
            {
                Text = notes,
                TextWrapping = TextWrapping.Wrap,
                FontSize = 13,
            },
        });
        body.Children.Add(progressPanel);
        body.Children.Add(statusText);
        var dialog = new ContentDialog
        {
            Title = Loc.F("发现新版本 LiteMD {0}", info.LatestVersion),
            Content = body,
            PrimaryButtonText = canDownload ? Loc.T("下载并安装") : Loc.T("打开发布页"),
            CloseButtonText = Loc.T("稍后"),
            DefaultButton = ContentDialogButton.Close,
            XamlRoot = _root.XamlRoot,
        };
        string? downloadedPath = null;
        var downloading = false;
        dialog.PrimaryButtonClick += async (_, args) =>
        {
            if (!canDownload) return;
            args.Cancel = true;
            if (downloading) return;
            downloading = true;
            dialog.IsPrimaryButtonEnabled = false;
            statusText.Visibility = Visibility.Collapsed;
            progressPanel.Visibility = Visibility.Visible;
            progressBar.IsIndeterminate = true;
            try
            {
                var progress = new Progress<double>(value =>
                {
                    var percent = Math.Clamp((int)Math.Round(value * 100), 0, 100);
                    progressBar.IsIndeterminate = false;
                    progressBar.Value = percent;
                    progressText.Text = Loc.F("正在下载更新… {0}%", percent);
                });
                downloadedPath = await UpdateService.DownloadAsync(info, progress);
                progressBar.IsIndeterminate = false;
                progressBar.Value = 100;
                progressText.Text = Loc.F("正在下载更新… {0}%", 100);
                downloading = false;
                dialog.Hide();
            }
            catch (Exception ex)
            {
                downloading = false;
                progressPanel.Visibility = Visibility.Collapsed;
                statusText.Text = ex.Message;
                statusText.Visibility = Visibility.Visible;
                dialog.IsPrimaryButtonEnabled = true;
            }
        };
        dialog.Closing += (_, args) =>
        {
            if (downloading) args.Cancel = true;
        };
        var result = await dialog.ShowAsync();
        if (!string.IsNullOrEmpty(downloadedPath))
        {
            UpdateService.OpenInstaller(downloadedPath);
        }
        else if (result == ContentDialogResult.Primary && !canDownload)
        {
            await Launcher.LaunchUriAsync(new Uri(info.ReleaseUrl));
        }
    }

    private bool IsSystemDark() =>
        Application.Current.RequestedTheme == ApplicationTheme.Dark;

    private void OnStateChanged()
    {
        if (_handlingStateChange) return;
        DispatcherQueue.TryEnqueue(() =>
        {
            if (_handlingStateChange) return;
            _handlingStateChange = true;
            try
            {
                _palette = Palette.Resolve(_state.Prefs.Theme, IsSystemDark());
                BuildRoot();
            }
            finally { _handlingStateChange = false; }
        });
    }

    // ── 窗口状态 ───────────────────────────────────────────────
    private sealed class WindowState
    {
        public int Width { get; set; } = 1280;
        public int Height { get; set; } = 800;
        public bool Remember { get; set; } = true;
    }

    private string WindowStatePath => Path.Combine(_state.Root, "window.json");

    private WindowState LoadWindowState()
    {
        try
        {
            if (File.Exists(WindowStatePath))
            {
                return Json.Parse<WindowState>(File.ReadAllText(WindowStatePath));
            }
        }
        catch { }
        return new WindowState();
    }

    private void SaveWindowState()
    {
        if (!_windowState.Remember) return;
        try
        {
            _windowState.Width = AppWindow.Size.Width;
            _windowState.Height = AppWindow.Size.Height;
            File.WriteAllText(WindowStatePath, Json.Write(_windowState));
        }
        catch { }
    }

    // ── 根结构 ─────────────────────────────────────────────────
    private void BuildRoot()
    {
        CancelSearch();
        var previousOffset = _readerScroll.VerticalOffset;
        _root = new Grid();
        _root.Background = Ui.Brush(_palette.Bg);
        if (_settingsOpen)
        {
            BuildSettingsRoot();
        }
        else
        {
            BuildReaderRoot();
        }
        Content = _root;
        AttachAccelerators();
        if (!_settingsOpen && _state.HasDocument && previousOffset > 0 && !_resetScrollOnNextRoot)
        {
            ApplyPendingScroll(_state.HasDocument ? previousOffset : null);
        }
        _resetScrollOnNextRoot = false;
    }

    private void AttachAccelerators()
    {
        _root.KeyboardAccelerators.Clear();
        void Add(VirtualKey key, Action action, VirtualKeyModifiers modifiers = VirtualKeyModifiers.Control)
        {
            var accelerator = new KeyboardAccelerator { Key = key, Modifiers = modifiers };
            accelerator.Invoked += (_, args) => { args.Handled = true; action(); };
            _root.KeyboardAccelerators.Add(accelerator);
        }
        Add(VirtualKey.F, () => { _searchOpen = true; BuildRoot(); _searchBox?.Focus(FocusState.Programmatic); });
        Add(VirtualKey.D, AddBookmark);
        Add((VirtualKey)188, () => { _settingsOpen = true; BuildRoot(); });
        Add(VirtualKey.Escape, CloseOverlay, VirtualKeyModifiers.None);
        Add(VirtualKey.F11, ToggleFullscreen, VirtualKeyModifiers.None);
        Add(VirtualKey.B, ToggleTheme);
    }

    private void ToggleFullscreen()
    {
        var presenter = AppWindow.Presenter;
        if (presenter is Microsoft.UI.Windowing.OverlappedPresenter overlapped)
        {
            overlapped.SetBorderAndTitleBar(overlapped.State != Microsoft.UI.Windowing.OverlappedPresenterState.Maximized, true);
            if (overlapped.State == Microsoft.UI.Windowing.OverlappedPresenterState.Maximized)
                overlapped.Restore();
            else
                overlapped.Maximize();
        }
    }

    private void CloseOverlay()
    {
        if (_settingsOpen)
        {
            _settingsOpen = false;
            BuildRoot();
        }
        else if (_searchOpen)
        {
            _searchOpen = false;
            BuildRoot();
        }
    }

    // ── 阅读器主界面 ───────────────────────────────────────────
    private void BuildReaderRoot()
    {
        var rows = new Grid();
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(40) });
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(30) });
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });

        var titleBar = BuildTitleBar();
        Grid.SetRow(titleBar, 0);
        rows.Children.Add(titleBar);
        var menu = BuildWindowsMenu();
        Grid.SetRow(menu, 1);
        rows.Children.Add(menu);

        var workspace = new Grid();
        workspace.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(252) });
        workspace.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var sidebar = BuildSidebar();
        Grid.SetColumn(sidebar, 0);
        workspace.Children.Add(sidebar);
        var main = BuildMainArea();
        Grid.SetColumn(main, 1);
        workspace.Children.Add(main);
        Grid.SetRow(workspace, 2);
        rows.Children.Add(workspace);

        var statusBar = BuildStatusBar();
        Grid.SetRow(statusBar, 3);
        rows.Children.Add(statusBar);
        _root.Children.Add(rows);
        _root.AllowDrop = true;
        _root.DragOver += (_, e) => { e.AcceptedOperation = DataPackageOperation.Copy; };
        _root.Drop += OnDrop;
    }

    private Grid BuildTitleBar()
    {
        var bar = new Grid
        {
            Background = Ui.Brush(_palette.Surface),
            Height = 40,
            Padding = new Thickness(14, 0, 152, 0),
        };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var title = new TextBlock
        {
            Text = _state.Meta is null ? "LiteMD" : $"{_state.Meta.Title} — LiteMD",
            FontSize = 13,
            FontFamily = Ui.Sans,
            Foreground = Ui.Brush(_palette.Text),
            VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis,
        };
        Grid.SetColumn(title, 0);
        bar.Children.Add(title);

        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        actions.Children.Add(Ui.IconButton("\uE721", Loc.T("文内搜索（Ctrl+F）"), () =>
        {
            _searchOpen = true;
            BuildRoot();
            _searchBox?.Focus(FocusState.Programmatic);
        }, _palette.Muted, null, 16, 30, 30));
        actions.Children.Add(Ui.IconButton("\uE8A4", Loc.T("添加书签（Ctrl+D）"), AddBookmark, _palette.Muted, null, 16, 30, 30));
        actions.Children.Add(Ui.IconButton(_palette.IsDark ? "\uE706" : "\uE728", Loc.T("切换主题（Ctrl+B）"), ToggleTheme, _palette.Muted, null, 16, 30, 30));
        actions.Children.Add(Ui.IconButton("\uE713", Loc.T("设置（Ctrl+,）"), () =>
        {
            _settingsOpen = true;
            BuildRoot();
        }, _palette.Muted, null, 16, 30, 30));
        Grid.SetColumn(actions, 1);
        bar.Children.Add(actions);
        SetTitleBar(bar);
        return bar;
    }

    private Grid BuildWindowsMenu()
    {
        var menu = new Grid
        {
            Background = Ui.Brush(_palette.Surface),
            Height = 30,
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(0, 0, 0, 1),
            Padding = new Thickness(10, 0, 10, 0),
        };
        var items = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        void Item(string label, Action action, string tip)
        {
            var button = new Button
            {
                Content = new TextBlock { Text = label, FontSize = 13, Foreground = Ui.Brush(_palette.Text) },
                Background = BrushTransparent(),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 0, 10, 0),
                Height = 24,
                MinHeight = 0,
                CornerRadius = new CornerRadius(4),
            };
            ToolTipService.SetToolTip(button, tip);
            button.Click += (_, _) => action();
            items.Children.Add(button);
        }
        Item(Loc.T("文件"), PickAndOpen, Loc.T("打开 Markdown 文件（Ctrl+O）"));
        Item(Loc.T("编辑"), () => { if (_state.HasDocument) { _searchOpen = true; BuildRoot(); } }, Loc.T("在文档中查找"));
        Item(Loc.T("查看"), ToggleTheme, Loc.T("切换主题（Ctrl+B）"));
        Item(Loc.T("帮助"), () => ShowInfo("LiteMD", Loc.T("LiteMD 0.1.0 · Rust 内核 · WinUI 3 壳。\n打开 Markdown 文件即可阅读，所有数据保存在本机。")), Loc.T("关于 LiteMD"));
        menu.Children.Add(items);
        return menu;
    }

    private static SolidColorBrush BrushTransparent() => Ui.Brush(Windows.UI.Color.FromArgb(0, 0, 0, 0));

    private Grid BuildSidebar()
    {
        var panel = new Grid
        {
            Background = Ui.Brush(_palette.Surface2),
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(0, 0, 1, 0),
        };
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        // 文档信息
        var head = new StackPanel { Spacing = 7, Padding = new Thickness(18, 20, 18, 14) };
        head.Children.Add(new TextBlock
        {
            Text = Loc.T("正在阅读"),
            FontSize = 11,
            FontWeight = FontWeights.SemiBold,
            Foreground = Ui.Brush(_palette.PrimaryStrong),
            FontFamily = Ui.Sans,
        });
        head.Children.Add(new TextBlock
        {
            Text = _state.Meta?.Title ?? Loc.T("尚未打开文档"),
            FontSize = 16.5,
            FontWeight = FontWeights.SemiBold,
            FontFamily = Ui.Serif,
            Foreground = Ui.Brush(_palette.Text),
            TextTrimming = TextTrimming.CharacterEllipsis,
            TextWrapping = TextWrapping.NoWrap,
        });
        var fileRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 5 };
        fileRow.Children.Add(new TextBlock
        {
            Text = _state.CurrentPath is null ? Loc.T("选择一个 Markdown 文件") : $"{Path.GetFileName(_state.CurrentPath)} · {FormatSize(_state.Meta?.Size ?? 0)}",
            FontSize = 11,
            Foreground = Ui.Brush(_palette.Muted),
            TextTrimming = TextTrimming.CharacterEllipsis,
            TextWrapping = TextWrapping.NoWrap,
        });
        head.Children.Add(fileRow);
        Grid.SetRow(head, 0);
        panel.Children.Add(head);

        // 目录 / 书签 / 最近
        var tabs = new Grid
        {
            Background = Ui.Brush(_palette.Surface),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(3),
            Margin = new Thickness(12, 0, 12, 0),
            ColumnSpacing = 2,
        };
        for (var i = 0; i < 3; i++) tabs.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var tabNames = new[] { ("toc", Loc.T("目录")), ("mark", Loc.T("书签")), ("recent", Loc.T("最近")) };
        for (var i = 0; i < tabNames.Length; i++)
        {
            var (key, label) = tabNames[i];
            var active = _tab == key;
            var button = new Button
            {
                Content = new TextBlock
                {
                    Text = label,
                    FontSize = 13,
                    Foreground = Ui.Brush(active ? _palette.PrimaryStrong : _palette.Muted),
                    FontWeight = active ? FontWeights.SemiBold : FontWeights.Normal,
                    HorizontalAlignment = HorizontalAlignment.Center,
                },
                Background = active ? Ui.Brush(_palette.Surface) : BrushTransparent(),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(0),
                Height = 28,
                MinHeight = 0,
                CornerRadius = new CornerRadius(4),
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
            };
            button.Click += (_, _) =>
            {
                _tab = key;
                BuildRoot();
            };
            Grid.SetColumn(button, i);
            tabs.Children.Add(button);
        }
        Grid.SetRow(tabs, 1);
        panel.Children.Add(tabs);

        var bodyScroll = new ScrollViewer
        {
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            Content = _sidebarBody,
        };
        _sidebarScroll = bodyScroll;
        bodyScroll.ViewChanged += (_, _) => RenderVisibleOutline();
        Grid.SetRow(bodyScroll, 2);
        panel.Children.Add(bodyScroll);
        BuildSidebarBody();

        // 底部进度与打开文件
        var foot = new StackPanel
        {
            Spacing = 7,
            Padding = new Thickness(16, 12, 16, 14),
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(0, 1, 0, 0),
        };
        var progressRow = new Grid();
        progressRow.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        progressRow.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        progressRow.Children.Add(new TextBlock { Text = Loc.T("阅读进度"), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) });
        _progressLabel = new TextBlock
        {
            Text = $"{CurrentPercent():0}%",
            FontSize = 13,
            FontWeight = FontWeights.SemiBold,
            Foreground = Ui.Brush(_palette.PrimaryStrong),
            HorizontalAlignment = HorizontalAlignment.Right,
        };
        Grid.SetColumn(_progressLabel, 1);
        progressRow.Children.Add(_progressLabel);
        foot.Children.Add(progressRow);
        _progressBar = new ProgressBar
        {
            Minimum = 0,
            Maximum = 100,
            Value = CurrentPercent(),
            Height = 3,
            Foreground = Ui.Brush(_palette.Primary),
            Background = Ui.Brush(_palette.Line),
            CornerRadius = new CornerRadius(99),
        };
        foot.Children.Add(_progressBar);
        var open = Ui.TextButton(Loc.T("打开文件"), PickAndOpen, _palette.Text, _palette.Surface, _palette.Line, 13, 32, 12);
        open.HorizontalAlignment = HorizontalAlignment.Stretch;
        open.Margin = new Thickness(0, 6, 0, 0);
        foot.Children.Add(open);
        Grid.SetRow(foot, 3);
        panel.Children.Add(foot);
        return panel;
    }

    private void BuildSidebarBody()
    {
        _sidebarBody.Children.Clear();
        _tocButtons.Clear();
        _tocVisibleStart = -1;
        _tocVisibleEnd = -1;
        switch (_tab)
        {
            case "toc":
                _tocTotal = _state.Outline.Count;
                if (_tocTotal == 0)
                {
                    _sidebarBody.Children.Add(EmptyHint(!_state.HasDocument ? Loc.T("打开文档后显示目录") : Loc.T("这份文档没有标题")));
                    return;
                }
                _sidebarBody.Padding = new Thickness(8, 12, 8, 16);
                RenderVisibleOutline(force: true);
                break;
            case "mark":
                BuildBookmarkList();
                break;
            case "recent":
                BuildRecentList();
                break;
        }
    }

    private Button BuildOutlineButton(OutlineItem item)
    {
        var indent = Math.Max(0, (int)item.Level - 1) * 12;
        var active = item.Anchor == _currentAnchor;
        var text = new TextBlock
        {
            Text = item.Title,
            FontSize = item.Level <= 1 ? 13 : 12,
            Foreground = Ui.Brush(active ? _palette.PrimaryStrong : _palette.Muted),
            TextTrimming = TextTrimming.CharacterEllipsis,
            TextWrapping = TextWrapping.NoWrap,
            FontWeight = active ? FontWeights.SemiBold : FontWeights.Normal,
        };
        var button = new Button
        {
            Content = text,
            Background = active ? Ui.Brush(_palette.PrimarySoft) : BrushTransparent(),
            BorderThickness = new Thickness(0),
            BorderBrush = Ui.Brush(_palette.Primary),
            Padding = new Thickness(10 + indent, 0, 8, 0),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Left,
            MinHeight = 30,
            CornerRadius = new CornerRadius(4),
            Margin = new Thickness(0, 1, 0, 1),
            Height = TocRowHeight - 2,
        };
        button.Click += (_, _) => ScrollToAnchor(item.Anchor);
        return button;
    }

    private void RenderVisibleOutline(bool force = false)
    {
        if (_tab != "toc" || _tocTotal <= 0 || _sidebarScroll is null) return;
        if (_state.Outline.Count != _tocTotal) return;
        var viewport = _sidebarScroll.ViewportHeight;
        if (viewport <= 0) viewport = 600;
        var overscan = 6;
        var first = Math.Max(0, (int)(_sidebarScroll.VerticalOffset / TocRowHeight) - overscan);
        var last = Math.Min(_tocTotal, first + (int)Math.Ceiling(viewport / TocRowHeight) + overscan * 2);
        if (!force && first == _tocVisibleStart && last == _tocVisibleEnd) return;
        _tocVisibleStart = first;
        _tocVisibleEnd = last;
        _tocButtons.Clear();
        _sidebarBody.Children.Clear();
        if (first > 0)
            _sidebarBody.Children.Add(new Border { Height = first * TocRowHeight });
        for (var index = first; index < last; index++)
        {
            var item = _state.Outline[index];
            var button = BuildOutlineButton(item);
            _tocButtons[item.Anchor] = button;
            _sidebarBody.Children.Add(button);
        }
        if (last < _tocTotal)
            _sidebarBody.Children.Add(new Border { Height = (_tocTotal - last) * TocRowHeight });
    }

    private void BuildBookmarkList()
    {
        _sidebarBody.Padding = new Thickness(8, 12, 8, 16);
        var bookmarks = _state.BookmarksFor(_state.Meta?.Id);
        var header = new Grid { Margin = new Thickness(4, 0, 4, 6) };
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        header.Children.Add(new TextBlock
        {
            Text = Loc.F("书签 · {0}", bookmarks.Count),
            FontSize = 11,
            FontWeight = FontWeights.SemiBold,
            Foreground = Ui.Brush(_palette.Muted),
            VerticalAlignment = VerticalAlignment.Center,
        });
        var add = Ui.IconButton("\uE710", Loc.T("为当前位置添加书签"), AddBookmark, _palette.Muted, null, 14, 26, 26);
        Grid.SetColumn(add, 1);
        header.Children.Add(add);
        _sidebarBody.Children.Add(header);
        if (bookmarks.Count == 0)
        {
            _sidebarBody.Children.Add(EmptyHint(Loc.T("还没有书签，在阅读时按 Ctrl+D 添加")));
            return;
        }
        foreach (var bookmark in bookmarks)
        {
            var row = new Border
            {
                BorderBrush = Ui.Brush(_palette.Primary),
                BorderThickness = new Thickness(2, 0, 0, 0),
                Padding = new Thickness(10, 4, 4, 4),
                Margin = new Thickness(0, 0, 0, 8),
            };
            var content = new StackPanel { Spacing = 6 };
            content.Children.Add(new TextBlock
            {
                Text = string.IsNullOrWhiteSpace(bookmark.Title) ? Loc.T("未命名书签") : bookmark.Title,
                FontFamily = Ui.Serif,
                FontSize = 13,
                LineHeight = 20,
                TextWrapping = TextWrapping.Wrap,
                MaxLines = 3,
                Foreground = Ui.Brush(_palette.Text),
            });
            var meta = new Grid();
            meta.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            meta.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            meta.Children.Add(new TextBlock
            {
                Text = $"{bookmark.ProgressPercent:0}%",
                FontSize = 11,
                Foreground = Ui.Brush(_palette.Muted),
            });
            var remove = Ui.IconButton("\uE74D", Loc.T("删除书签"), () => _state.RemoveBookmark(bookmark.Id), _palette.Muted, null, 12, 24, 24);
            Grid.SetColumn(remove, 1);
            meta.Children.Add(remove);
            content.Children.Add(meta);
            row.Child = content;
            _sidebarBody.Children.Add(row);
        }
    }

    private void BuildRecentList()
    {
        _sidebarBody.Padding = new Thickness(8, 12, 8, 16);
        var recent = _state.Recent;
        if (recent.Count == 0)
        {
            _sidebarBody.Children.Add(EmptyHint(Loc.T("还没有打开过文件")));
            return;
        }
        var pinned = recent.Where(item => item.Pinned).ToList();
        var others = recent.Where(item => !item.Pinned).ToList();
        void Group(string label, int count)
        {
            _sidebarBody.Children.Add(new TextBlock
            {
                Text = $"{label} · {count}",
                FontSize = 11,
                FontWeight = FontWeights.SemiBold,
                Foreground = Ui.Brush(_palette.Muted),
                Margin = new Thickness(4, 8, 4, 4),
            });
        }
        void Row(RecentFile item)
        {
            var isCurrent = item.Path == _state.CurrentPath;
            var row = new Grid
            {
                ColumnSpacing = 8,
                Padding = new Thickness(6, 6, 4, 6),
                Background = isCurrent ? Ui.Brush(_palette.PrimarySoft) : BrushTransparent(),
                CornerRadius = new CornerRadius(4),
            };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(26) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var glyph = new TextBlock
            {
                Text = "\uE8A5",
                FontFamily = new FontFamily("Segoe MDL2 Assets"),
                FontSize = 15,
                Foreground = Ui.Brush(_palette.Muted),
                VerticalAlignment = VerticalAlignment.Center,
            };
            Grid.SetColumn(glyph, 0);
            row.Children.Add(glyph);
            var main = new StackPanel { Spacing = 2 };
            var titleText = new TextBlock
            {
                Text = string.IsNullOrWhiteSpace(item.Title) ? Path.GetFileName(item.Path) : item.Title,
                FontSize = 13,
                FontWeight = FontWeights.Medium,
                Foreground = Ui.Brush(isCurrent ? _palette.PrimaryStrong : _palette.Text),
                TextTrimming = TextTrimming.CharacterEllipsis,
                TextWrapping = TextWrapping.NoWrap,
            };
            var meta = new TextBlock
            {
                Text = $"{Path.GetFileName(item.Path)} · {_state.ProgressFor(item.DocumentId):0}%",
                FontSize = 11,
                Foreground = Ui.Brush(_palette.Muted),
                TextTrimming = TextTrimming.CharacterEllipsis,
                TextWrapping = TextWrapping.NoWrap,
            };
            main.Children.Add(titleText);
            main.Children.Add(meta);
            Grid.SetColumn(main, 1);
            row.Children.Add(main);
            var end = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2 };
            var pin = Ui.IconButton(item.Pinned ? "\uE735" : "\uE734", item.Pinned ? Loc.T("取消置顶") : Loc.T("置顶"), () => _state.TogglePin(item.DocumentId),
                item.Pinned ? _palette.Primary : _palette.Line, null, 13, 26, 26);
            var openButton = new Button
            {
                Content = row,
                Background = BrushTransparent(),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(0),
                MinHeight = 0,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
            };
            openButton.Click += (_, _) => OpenRecent(item);
            var container = new Grid();
            container.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            container.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(openButton, 0);
            container.Children.Add(openButton);
            end.Children.Add(pin);
            Grid.SetColumn(end, 1);
            container.Children.Add(end);
            // Grid row background highlight is handled by the inner row.
            _sidebarBody.Children.Add(container);
        }
        if (pinned.Count > 0)
        {
            Group(Loc.T("置顶"), pinned.Count);
            foreach (var item in pinned) Row(item);
        }
        if (others.Count > 0)
        {
            Group(Loc.T("最近打开"), others.Count);
            foreach (var item in others) Row(item);
        }
    }

    private void OpenRecent(RecentFile item)
    {
        if (!File.Exists(item.Path))
        {
            _ = ShowInfoAsync(Loc.T("文件不存在"), Loc.F("找不到文件：\n{0}\n\n它可能已被移动或删除。", item.Path));
            return;
        }
        OpenFile(item.Path);
    }

    private UIElement EmptyHint(string text) => new TextBlock
    {
        Text = text,
        FontSize = 12,
        Foreground = Ui.Brush(_palette.Muted),
        TextWrapping = TextWrapping.Wrap,
        Margin = new Thickness(10, 12, 10, 12),
        Opacity = 0.7,
    };

    private Grid BuildMainArea()
    {
        var grid = new Grid { Background = Ui.Brush(_palette.ReadingPaper) };
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        if (_searchOpen)
        {
            var searchDock = BuildSearchDock();
            Grid.SetRow(searchDock, 0);
            grid.Children.Add(searchDock);
        }
        var scroll = _readerScroll;
        var scrollContent = new Grid();
        scroll.Background = Ui.Brush(_palette.ReadingPaper);
        scroll.VerticalScrollBarVisibility = ScrollBarVisibility.Auto;
        scroll.HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled;

        if (!_state.HasDocument)
        {
            _anchors.Clear();
            DestroyLayout();
            _documentHeader = null;
            _titleAnchor = null;
            _articleHost.Children.Clear();
            _articleHost.Padding = new Thickness(56);
            _articleHost.VerticalAlignment = VerticalAlignment.Center;
            _articleHost.HorizontalAlignment = HorizontalAlignment.Center;
            _articleHost.MaxWidth = 560;
            _articleHost.Children.Add(new TextBlock
            {
                Text = "LiteMD",
                FontFamily = Ui.Serif,
                FontSize = 42,
                FontWeight = FontWeights.SemiBold,
                Foreground = Ui.Brush(_palette.ReadingInk),
                HorizontalAlignment = HorizontalAlignment.Center,
            });
            _articleHost.Children.Add(new TextBlock
            {
                Text = Loc.T("打开一份 Markdown 文档开始阅读"),
                FontSize = 15,
                Foreground = Ui.Brush(_palette.Muted),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 10, 0, 24),
            });
            var open = Ui.PrimaryButton(Loc.T("打开文件"), PickAndOpen, _palette);
            open.HorizontalAlignment = HorizontalAlignment.Center;
            _articleHost.Children.Add(open);
            _articleHost.Children.Add(new TextBlock
            {
                Text = Loc.T("也可以把文件拖到窗口中"),
                FontSize = 12,
                Foreground = Ui.Brush(_palette.Muted),
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 12, 0, 0),
            });
        }
        else
        {
            _articleHost.Children.Clear();
            _articleHost.Padding = new Thickness(56, 50, 56, 96);
            _articleHost.MaxWidth = Math.Clamp(_state.Prefs.ContentWidth, 600, 1200);
            _articleHost.HorizontalAlignment = HorizontalAlignment.Center;
            _articleHost.VerticalAlignment = VerticalAlignment.Top;
            _articleHost.Spacing = 0;
            _anchors.Clear();
            var header = BuildDocumentHeader();
            _documentHeader = header;
            _articleHost.Children.Add(header);
            _articleHost.Children.Add(BuildDocumentBody());
        }
        scroll.Content = _articleHost;
        Grid.SetRow(scroll, 1);
        grid.Children.Add(scroll);
        _readerScroll.ViewChanged -= OnReaderScrolled;
        _readerScroll.ViewChanged += OnReaderScrolled;
        return grid;
    }

    private UIElement BuildDocumentHeader()
    {
        var header = new StackPanel { Spacing = 12, Margin = new Thickness(0, 0, 0, 32) };
        var top = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        top.Children.Add(new Border { Width = 18, Height = 1, Background = Ui.Brush(_palette.Primary), VerticalAlignment = VerticalAlignment.Center });
        top.Children.Add(new TextBlock
        {
            Text = Loc.T("本地文档 · Markdown"),
            FontSize = 11,
            FontWeight = FontWeights.SemiBold,
            Foreground = Ui.Brush(_palette.Primary),
            FontFamily = Ui.Sans,
        });
        header.Children.Add(top);
        _headerTitleBlock = new TextBlock
        {
            Text = _state.Meta?.Title ?? Loc.T("未命名文档"),
            FontFamily = Ui.Serif,
            FontSize = 42,
            FontWeight = FontWeights.SemiBold,
            Foreground = Ui.Brush(_palette.ReadingInk),
            TextWrapping = TextWrapping.Wrap,
            LineHeight = 52,
        };
        header.Children.Add(_headerTitleBlock);
        var meta = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 18 };
        meta.Children.Add(new TextBlock { Text = _state.CurrentPath ?? "", FontSize = 11, Foreground = Ui.Brush(_palette.Muted), TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 520, TextWrapping = TextWrapping.NoWrap });
        meta.Children.Add(new TextBlock { Text = FormatSize(_state.Meta?.Size ?? 0), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) });
        header.Children.Add(meta);
        header.Children.Add(new Border { Height = 1, Background = Ui.Brush(_palette.ReadingRule), Margin = new Thickness(0, 8, 0, 0) });
        return header;
    }

    private UIElement BuildDocumentBody()
    {
        DestroyLayout();
        var body = new StackPanel { Spacing = 0 };
        _virtualBody = body;
        _bodyStart = 0;
        _bodyCount = 0;
        _visibleStart = -1;
        _visibleEnd = -1;
        _titleAnchor = null;
        if (!_state.HasDocument || _state.BlockCount <= 0) return body;

        var count = _state.BlockCount;
        var first = _state.Block(0);
        if (count > 0 && first.ValueKind == JsonValueKind.Object && IsFirstTitleBlock(first))
        {
            _bodyStart = 1;
            if (first.TryGetProperty("anchor", out var anchorValue))
            {
                _titleAnchor = anchorValue.GetString();
                if (_titleAnchor is not null && _headerTitleBlock is not null)
                {
                    _anchors[_titleAnchor] = _headerTitleBlock;
                }
            }
        }
        _bodyCount = Math.Max(0, count - _bodyStart);
        _contentWidth = Math.Max(300, Math.Clamp(_state.Prefs.ContentWidth, 600, 1200) - 112);
        _baseDirectory = _state.CurrentPath is null ? null : Path.GetDirectoryName(_state.CurrentPath);
        if (_bodyCount == 0) return body;

        try
        {
            _layout = LiteMdNative.LayoutNew((uint)_bodyCount, 72f);
        }
        catch
        {
            _layout = IntPtr.Zero;
        }
        if (_layout == IntPtr.Zero)
        {
            // FFI 布局句柄不可用时退回完整渲染，保证阅读功能不中断。
            var all = _state.BlockRange(_bodyStart, _bodyCount);
            var fallback = MarkdownRenderer.RenderBlocks(all, _palette, _state.Prefs, _anchors, _contentWidth, _baseDirectory);
            foreach (var element in fallback) body.Children.Add(element);
            return body;
        }

        _virtualTopSpacer = new Border { Height = 0 };
        _virtualBottomSpacer = new Border { Height = 0 };
        _virtualContent = new StackPanel { Spacing = 0 };
        body.Children.Add(_virtualTopSpacer);
        body.Children.Add(_virtualContent);
        body.Children.Add(_virtualBottomSpacer);
        RenderVisibleWindow(force: true);
        if (!_state.IsFullyIndexed) StartIndexTimer();
        return body;
    }

    private void DestroyLayout()
    {
        _indexTimer?.Stop();
        _visibleStart = -1;
        _visibleEnd = -1;
        _virtualBody = null;
        _virtualContent = null;
        _virtualTopSpacer = null;
        _virtualBottomSpacer = null;
        if (_layout != IntPtr.Zero)
        {
            try { LiteMdNative.LayoutFree(_layout); } catch { }
            _layout = IntPtr.Zero;
        }
    }

    private void StartIndexTimer()
    {
        _indexTimer?.Stop();
        _indexTimer = DispatcherQueue.CreateTimer();
        _indexTimer.Interval = TimeSpan.FromMilliseconds(120);
        _indexTimer.IsRepeating = true;
        _indexTimer.Tick += (_, _) =>
        {
            if (!_state.HasDocument)
            {
                _indexTimer?.Stop();
                return;
            }
            if (_state.IsFullyIndexed)
            {
                _indexTimer?.Stop();
                _state.RefreshAfterIndexing();
                if (_state.DeferredRestoreReady)
                {
                    DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
                    {
                        if (_state.DeferredRestoreReady)
                        {
                            ApplyPendingScroll(finishDeferredRestore: true);
                        }
                    });
                }
            }
        };
        _indexTimer.Start();
    }

    private double HeaderOffset()
    {
        if (_documentHeader is null) return 0;
        try
        {
            return _documentHeader.TransformToVisual(_articleHost)
                .TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
        }
        catch
        {
            return 0;
        }
    }

    private (int Start, int End) LayoutVisibleRange(double scrollTop, double viewport)
    {
        if (_layout == IntPtr.Zero) return (0, 0);
        try
        {
            var json = LiteMdNative.LayoutVisibleRangeJson(_layout, scrollTop, viewport);
            using var doc = JsonDocument.Parse(json);
            return (doc.RootElement.GetProperty("start").GetInt32(),
                doc.RootElement.GetProperty("end").GetInt32());
        }
        catch
        {
            return (0, 0);
        }
    }

    private double LayoutTop(int bodyIndex)
    {
        if (_layout == IntPtr.Zero || bodyIndex < 0 || bodyIndex >= _bodyCount) return 0;
        try
        {
            var json = LiteMdNative.LayoutBlockOffsetJson(_layout, (uint)bodyIndex);
            using var doc = JsonDocument.Parse(json);
            return doc.RootElement.GetProperty("top").GetDouble();
        }
        catch
        {
            return 0;
        }
    }

    private double LayoutTotal()
    {
        if (_layout == IntPtr.Zero) return 0;
        try
        {
            var json = LiteMdNative.LayoutInfoJson(_layout);
            using var doc = JsonDocument.Parse(json);
            return doc.RootElement.GetProperty("total_height").GetDouble();
        }
        catch
        {
            return 0;
        }
    }

    private int LayoutBodyIndexAtOffset(double offset)
    {
        if (_layout == IntPtr.Zero) return 0;
        try
        {
            var json = LiteMdNative.LayoutBlockAtOffsetJson(_layout, Math.Max(0, offset));
            using var doc = JsonDocument.Parse(json);
            var value = doc.RootElement.GetProperty("index");
            return value.ValueKind == JsonValueKind.Number
                ? Math.Clamp(value.GetInt32(), 0, Math.Max(0, _bodyCount - 1))
                : 0;
        }
        catch
        {
            return 0;
        }
    }

    private double BlockOffset(int blockIndex)
    {
        if (_layout == IntPtr.Zero || _bodyCount <= 0) return 0;
        var bodyIndex = blockIndex - _bodyStart;
        if (bodyIndex < 0) return 0;
        bodyIndex = Math.Min(bodyIndex, _bodyCount - 1);
        return HeaderOffset() + LayoutTop(bodyIndex) - 20;
    }

    private void RenderVisibleWindow(bool force = false)
    {
        if (_layout == IntPtr.Zero || _bodyCount <= 0 || _virtualContent is null ||
            _virtualTopSpacer is null || _virtualBottomSpacer is null || _renderingWindow)
        {
            return;
        }
        var scrollTop = Math.Max(0, _readerScroll.VerticalOffset - HeaderOffset());
        var viewport = _readerScroll.ViewportHeight;
        if (viewport <= 1) viewport = 800;
        var (rangeStart, rangeEnd) = LayoutVisibleRange(scrollTop, viewport);
        const int Overscan = 4;
        var start = Math.Max(0, rangeStart - Overscan);
        var end = Math.Min(_bodyCount, rangeEnd + Overscan);
        if (!force && start == _visibleStart && end == _visibleEnd) return;

        _renderingWindow = true;
        try
        {
            _virtualContent.Children.Clear();
            _anchors.Clear();
            if (_titleAnchor is not null && _headerTitleBlock is not null)
            {
                _anchors[_titleAnchor] = _headerTitleBlock;
            }
            var blocks = _state.BlockRange(_bodyStart + start, end - start);
            var limit = Math.Min(blocks.Count, end - start);
            for (var i = 0; i < limit; i++)
            {
                var bodyIndex = start + i;
                var element = MarkdownRenderer.RenderBlock(blocks[i], _palette, _state.Prefs, _anchors, _contentWidth, _baseDirectory);
                if (element is null)
                {
                    LiteMdNative.LayoutSetHeight(_layout, (uint)bodyIndex, 0f);
                    continue;
                }
                element.Measure(new Windows.Foundation.Size(_contentWidth, double.PositiveInfinity));
                var height = (float)Math.Max(1.0, element.DesiredSize.Height);
                LiteMdNative.LayoutSetHeight(_layout, (uint)bodyIndex, height);
                _virtualContent.Children.Add(element);
            }
            _visibleStart = start;
            _visibleEnd = end;
            _virtualTopSpacer.Height = LayoutTop(start);
            _virtualBottomSpacer.Height = end < _bodyCount
                ? Math.Max(0, LayoutTotal() - LayoutTop(end))
                : 0;
        }
        catch
        {
            // 单次窗口重建失败不抛出到 UI 线程，下一次滚动会重试。
        }
        finally
        {
            _renderingWindow = false;
        }
    }

    private bool IsFirstTitleBlock(JsonElement block)
    {
        if (_state.Meta is null) return false;
        if (!block.TryGetProperty("type", out var type) || type.GetString() != "heading") return false;
        if (!block.TryGetProperty("level", out var level) || level.GetInt32() != 1) return false;
        return string.Equals(LiteMdState.PlainText(block).Trim(), _state.Meta.Title.Trim(), StringComparison.Ordinal);
    }

    private StackPanel BuildSearchDock()
    {
        var dock = new StackPanel
        {
            Background = Ui.Brush(_palette.ReadingPaper),
            Padding = new Thickness(56, 18, 56, 6),
            MaxWidth = 800,
            HorizontalAlignment = HorizontalAlignment.Center,
        };
        var box = new Border
        {
            Background = Ui.Brush(_palette.Surface),
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(6),
            Padding = new Thickness(12, 0, 8, 0),
            Height = 38,
        };
        var boxGrid = new Grid { ColumnSpacing = 8 };
        boxGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        boxGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        _searchBox = new TextBox
        {
            Text = _searchQuery,
            PlaceholderText = Loc.T("在文档中搜索…"),
            Background = BrushTransparent(),
            BorderThickness = new Thickness(0),
            Padding = new Thickness(0),
            MinHeight = 0,
            Height = 34,
            FontSize = 13,
            Foreground = Ui.Brush(_palette.Text),
            VerticalAlignment = VerticalAlignment.Center,
        };
        _searchBox.TextChanged += (_, _) =>
        {
            _searchQuery = _searchBox?.Text ?? "";
            UpdateSearchResults();
        };
        Grid.SetColumn(_searchBox, 0);
        boxGrid.Children.Add(_searchBox);
        var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        _searchCountLabel = new TextBlock
        {
            Text = "0/0",
            FontSize = 11,
            Foreground = Ui.Brush(_palette.Muted),
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(0, 0, 6, 0),
        };
        controls.Children.Add(_searchCountLabel);
        controls.Children.Add(Ui.IconButton("\uE70E", Loc.T("上一个（Shift+Enter）"), () => NavigateResult(-1), _palette.Muted, null, 13, 26, 26));
        controls.Children.Add(Ui.IconButton("\uE70D", Loc.T("下一个（Enter）"), () => NavigateResult(1), _palette.Muted, null, 13, 26, 26));
        controls.Children.Add(Ui.IconButton("\uE711", Loc.T("关闭搜索（Esc）"), CloseOverlay, _palette.Muted, null, 13, 26, 26));
        Grid.SetColumn(controls, 1);
        boxGrid.Children.Add(controls);
        box.Child = boxGrid;
        dock.Children.Add(box);
        _searchResultsPanel = new StackPanel { Spacing = 0, Margin = new Thickness(0, 10, 0, 0) };
        dock.Children.Add(Ui.Card(_searchResultsPanel, _palette, new Thickness(6), 8));
        UpdateSearchResults();
        return dock;
    }

    private void UpdateSearchResults()
    {
        if (_searchResultsPanel is null) return;
        _searchGeneration++;
        var generation = _searchGeneration;
        _searchCancellation?.Cancel();
        _searchCancellation = null;
        _searchResults = [];
        _currentResult = -1;
        _searchDone = false;
        if (string.IsNullOrWhiteSpace(_searchQuery))
        {
            _searchDone = true;
            RenderSearchResults();
            return;
        }
        _searchResultsPanel.Children.Clear();
        _searchCountLabel!.Text = "0/0";
        var search = _state.StartSearch(_searchQuery, false, out var documentHandle);
        var searchDocument = documentHandle;
        if (search == IntPtr.Zero)
        {
            _searchDone = true;
            RenderSearchResults();
            return;
        }
        var cancellation = new CancellationTokenSource();
        _searchCancellation = cancellation;
        var token = cancellation.Token;
        _ = Task.Run(() =>
        {
            var matches = new List<SearchMatch>();
            try
            {
                while (!token.IsCancellationRequested)
                {
                    var json = LiteMdNative.SearchNextJson(search, 256, 50);
                    var batch = JsonSerializer.Deserialize<List<SearchMatch>>(json, Json.Options) ?? [];
                    if (token.IsCancellationRequested) break;
                    if (batch.Count > 0)
                    {
                        matches = [.. matches, .. batch];
                        var snapshot = matches.ToList();
                        DispatcherQueue.TryEnqueue(() =>
                        {
                            if (generation != _searchGeneration) return;
                            _searchResults = _state.BuildSearchResults(snapshot, searchDocument).ToList();
                            _searchDone = false;
                            RenderSearchResults();
                        });
                    }
                    if (LiteMdNative.SearchIsDone(search))
                    {
                        while (!token.IsCancellationRequested)
                        {
                            var restJson = LiteMdNative.SearchNextJson(search, 1024, 0);
                            var rest = JsonSerializer.Deserialize<List<SearchMatch>>(restJson, Json.Options) ?? [];
                            if (rest.Count == 0) break;
                            matches = [.. matches, .. rest];
                            var snapshot = matches.ToList();
                            DispatcherQueue.TryEnqueue(() =>
                            {
                                if (generation != _searchGeneration) return;
                                _searchResults = _state.BuildSearchResults(snapshot, searchDocument).ToList();
                                _searchDone = false;
                                RenderSearchResults();
                            });
                        }
                        break;
                    }
                }
            }
            catch
            {
            }
            finally
            {
                LiteMdNative.SearchCancel(search);
                LiteMdNative.SearchFree(search);
            }
            DispatcherQueue.TryEnqueue(() =>
            {
                if (generation != _searchGeneration) return;
                _searchDone = true;
                RenderSearchResults();
            });
        });
    }

    private void CancelSearch()
    {
        _searchGeneration++;
        _searchCancellation?.Cancel();
        _searchCancellation = null;
        _searchDone = true;
    }

    private void RenderSearchResults()
    {
        if (_searchResultsPanel is null) return;
        _searchResultsPanel.Children.Clear();
        if (string.IsNullOrWhiteSpace(_searchQuery))
        {
            _searchCountLabel!.Text = Loc.T("搜索");
            _searchResultsPanel.Children.Add(new TextBlock { Text = Loc.T("输入关键词开始搜索"), FontSize = 12, Foreground = Ui.Brush(_palette.Muted), Margin = new Thickness(10, 8, 10, 8) });
            return;
        }
        if (_searchResults.Count == 0)
        {
            _searchCountLabel!.Text = "0/0";
            if (_searchDone)
            {
                _searchResultsPanel.Children.Add(new TextBlock { Text = Loc.T("没有匹配结果"), FontSize = 12, Foreground = Ui.Brush(_palette.Muted), Margin = new Thickness(10, 8, 10, 8) });
            }
            return;
        }
        _currentResult = Math.Clamp(_currentResult < 0 ? 0 : _currentResult, 0, _searchResults.Count - 1);
        _searchCountLabel!.Text = $"{_currentResult + 1}/{_searchResults.Count}";
        for (var i = 0; i < _searchResults.Count; i++)
        {
            var result = _searchResults[i];
            var isCurrent = i == _currentResult;
            var panel = new StackPanel { Spacing = 3 };
            var top = new Grid();
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            top.Children.Add(new TextBlock { Text = result.Section, FontSize = 11, Foreground = Ui.Brush(_palette.Muted) });
            var num = new TextBlock { Text = Loc.F("第 {0} 段", result.BlockIndex + 1), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) };
            Grid.SetColumn(num, 1);
            top.Children.Add(num);
            panel.Children.Add(top);
            panel.Children.Add(new TextBlock
            {
                Text = result.Excerpt,
                FontFamily = Ui.Serif,
                FontSize = 13,
                Foreground = Ui.Brush(_palette.Text),
                LineHeight = 20,
                TextWrapping = TextWrapping.Wrap,
            });
            var button = new Button
            {
                Content = panel,
                Background = isCurrent ? Ui.Brush(_palette.PrimarySoft) : BrushTransparent(),
                BorderThickness = new Thickness(0),
                Padding = new Thickness(10, 9, 10, 9),
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
                CornerRadius = new CornerRadius(4),
                MinHeight = 0,
            };
            var index = i;
            button.Click += (_, _) =>
            {
                _currentResult = index;
                _searchCountLabel!.Text = $"{_currentResult + 1}/{_searchResults.Count}";
                ScrollToBlock(result.BlockIndex);
                RenderSearchResults();
            };
            _searchResultsPanel.Children.Add(button);
        }
    }

    private void NavigateResult(int delta)
    {
        if (_searchResults.Count == 0) return;
        _currentResult = (_currentResult + delta + _searchResults.Count) % _searchResults.Count;
        _searchCountLabel!.Text = $"{_currentResult + 1}/{_searchResults.Count}";
        ScrollToBlock(_searchResults[_currentResult].BlockIndex);
        RenderSearchResults();
    }

    private void ScrollToBlock(int blockIndex)
    {
        if (_layout == IntPtr.Zero || _bodyCount <= 0) return;
        _restoring = true;
        _readerScroll.ChangeView(null, Math.Max(0, BlockOffset(blockIndex)), null, true);
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            _restoring = false;
            RenderVisibleWindow(force: true);
            UpdateCurrentAnchor();
        });
    }

    private Grid BuildStatusBar()
    {
        var bar = new Grid
        {
            Height = 28,
            Background = Ui.Brush(_palette.Bg),
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(0, 1, 0, 0),
            Padding = new Thickness(16, 0, 16, 0),
        };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var left = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
        left.Children.Add(new TextBlock
        {
            Text = _state.CurrentPath ?? Loc.T("没有打开文件"),
            FontFamily = Ui.Mono,
            FontSize = 11,
            Foreground = Ui.Brush(_palette.Muted),
            TextTrimming = TextTrimming.CharacterEllipsis,
            TextWrapping = TextWrapping.NoWrap,
            MaxWidth = 700,
        });
        Grid.SetColumn(left, 0);
        bar.Children.Add(left);
        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 16, VerticalAlignment = VerticalAlignment.Center };
        _statusRead = new TextBlock { Text = Loc.F("已读 {0:0}%", CurrentPercent()), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) };
        right.Children.Add(_statusRead);
        right.Children.Add(new TextBlock { Text = "·", FontSize = 11, Foreground = Ui.Brush(_palette.Line) });
        right.Children.Add(new TextBlock { Text = _state.WordCount(), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) });
        right.Children.Add(new TextBlock { Text = "·", FontSize = 11, Foreground = Ui.Brush(_palette.Line) });
        right.Children.Add(new TextBlock { Text = "Windows 11", FontSize = 11, Foreground = Ui.Brush(_palette.Muted) });
        Grid.SetColumn(right, 1);
        bar.Children.Add(right);
        return bar;
    }

    // ── 设置页 ─────────────────────────────────────────────────
    private void BuildSettingsRoot()
    {
        _root = new Grid { Background = Ui.Brush(_palette.Bg) };
        var rows = new Grid();
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(40) });
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        rows.RowDefinitions.Add(new RowDefinition { Height = new GridLength(28) });

        var titleBar = new Grid { Height = 40, Background = Ui.Brush(_palette.Surface), Padding = new Thickness(14, 0, 152, 0) };
        titleBar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        titleBar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        titleBar.Children.Add(new TextBlock { Text = Loc.T("设置 — LiteMD"), FontSize = 13, Foreground = Ui.Brush(_palette.Text), VerticalAlignment = VerticalAlignment.Center });
        var close = Ui.IconButton("\uE711", Loc.T("关闭设置（Esc）"), () => { _settingsOpen = false; BuildRoot(); }, _palette.Muted, null, 16, 30, 30);
        Grid.SetColumn(close, 1);
        titleBar.Children.Add(close);
        Grid.SetRow(titleBar, 0);
        rows.Children.Add(titleBar);

        var layout = new Grid();
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(220) });
        layout.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var nav = new StackPanel
        {
            Padding = new Thickness(10, 18, 10, 18),
            Background = Ui.Brush(_palette.Bg),
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(0, 0, 1, 0),
        };
        nav.Children.Add(new TextBlock { Text = Loc.T("设置"), FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = Ui.Brush(_palette.Muted), Margin = new Thickness(10, 0, 10, 10) });
        var settingsScroll = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Background = Ui.Brush(_palette.Bg) };
        var settingsMain = new StackPanel { MaxWidth = 720, Padding = new Thickness(40, 28, 40, 60), Spacing = 0 };
        foreach (var (label, glyph, target) in new[] { (Loc.T("外观"), "\uE728", "appearance"), (Loc.T("阅读"), "\uE8A5", "reading"), (Loc.T("通用"), "\uE713", "general"), (Loc.T("关于"), "\uE736", "about") })
        {
            var button = new Button
            {
                Content = new StackPanel
                {
                    Orientation = Orientation.Horizontal,
                    Spacing = 10,
                    Children =
                    {
                        new FontIcon { Glyph = glyph, FontSize = 15 },
                        new TextBlock { Text = label, FontSize = 13, VerticalAlignment = VerticalAlignment.Center },
                    },
                },
                HorizontalAlignment = HorizontalAlignment.Stretch,
                HorizontalContentAlignment = HorizontalAlignment.Left,
                Background = BrushTransparent(),
                BorderThickness = new Thickness(0),
                Height = 34,
                MinHeight = 0,
                Padding = new Thickness(10, 0, 10, 0),
                Foreground = Ui.Brush(_palette.Muted),
                CornerRadius = new CornerRadius(4),
            };
            button.Click += (_, _) =>
            {
                var targetElement = settingsMain.Children.OfType<FrameworkElement>().FirstOrDefault(e => (e.Tag as string) == target);
                if (targetElement is not null)
                {
                    var y = targetElement.TransformToVisual(settingsMain).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
                    settingsScroll.ChangeView(null, Math.Max(0, y - 12), null, true);
                }
            };
            nav.Children.Add(button);
        }
        Grid.SetColumn(nav, 0);
        layout.Children.Add(nav);
        Grid.SetColumn(settingsScroll, 1);
        layout.Children.Add(settingsScroll);
        settingsScroll.Content = settingsMain;
        Grid.SetRow(layout, 1);
        rows.Children.Add(layout);

        // 设置内容
        settingsMain.Children.Add(new TextBlock { Text = Loc.T("设置"), FontFamily = Ui.Serif, FontSize = 28, FontWeight = FontWeights.SemiBold, Foreground = Ui.Brush(_palette.Text) });
        settingsMain.Children.Add(new TextBlock { Text = Loc.T("让页面适合你，然后忘掉这些设置。"), FontSize = 13, Foreground = Ui.Brush(_palette.Muted), Margin = new Thickness(0, 4, 0, 22) });
        BuildSettingsContent(settingsMain);

        var status = new Grid
        {
            Height = 28,
            Background = Ui.Brush(_palette.Bg),
            BorderBrush = Ui.Brush(_palette.Line),
            BorderThickness = new Thickness(0, 1, 0, 0),
            Padding = new Thickness(16, 0, 16, 0),
        };
        status.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        status.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        status.Children.Add(new TextBlock { Text = Loc.T("首选项"), FontSize = 11, Foreground = Ui.Brush(_palette.Muted), VerticalAlignment = VerticalAlignment.Center });
        var statusRight = new TextBlock { Text = "LiteMD 0.1.0 · Windows", FontSize = 11, Foreground = Ui.Brush(_palette.Muted), VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(statusRight, 1);
        status.Children.Add(statusRight);
        Grid.SetRow(status, 2);
        rows.Children.Add(status);
        _root.Children.Add(rows);
    }

    private void BuildSettingsContent(StackPanel main)
    {
        void Section(string title, string tag, StackPanel card)
        {
            var section = new StackPanel { Spacing = 8, Margin = new Thickness(0, 0, 0, 22), Tag = tag };
            section.Children.Add(new TextBlock { Text = title, FontSize = 11, FontWeight = FontWeights.SemiBold, Foreground = Ui.Brush(_palette.Muted) });
            section.Children.Add(Ui.Card(card, _palette, new Thickness(0), 6));
            main.Children.Add(section);
        }
        StackPanel Row(string title, string desc, UIElement control)
        {
            var row = new Grid { Padding = new Thickness(16, 10, 16, 10), MinHeight = 52, ColumnSpacing = 24 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var label = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            label.Children.Add(new TextBlock { Text = title, FontSize = 13, FontWeight = FontWeights.Medium, Foreground = Ui.Brush(_palette.Text) });
            label.Children.Add(new TextBlock { Text = desc, FontSize = 11, Foreground = Ui.Brush(_palette.Muted), TextWrapping = TextWrapping.Wrap });
            Grid.SetColumn(label, 0);
            row.Children.Add(label);
            if (control is FrameworkElement controlElement) Grid.SetColumn(controlElement, 1);
            row.Children.Add(control);
            return new StackPanel { Children = { row, Ui.Divider(_palette) } };
        }
        StackPanel CardWithRows(params UIElement[] rows)
        {
            var card = new StackPanel();
            for (var i = 0; i < rows.Length; i++)
            {
                if (rows[i] is StackPanel wrapper && wrapper.Children.Count == 2 && wrapper.Children[1] is Border divider)
                {
                    card.Children.Add(wrapper.Children[0]);
                    if (i < rows.Length - 1) card.Children.Add(divider);
                }
                else card.Children.Add(rows[i]);
            }
            return card;
        }
        UIElement Segmented(string[] options, string current, Action<string> changed)
        {
            var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2, Padding = new Thickness(2) };
            var border = new Border { Background = Ui.Brush(_palette.Surface2), CornerRadius = new CornerRadius(4), Child = panel };
            foreach (var option in options)
            {
                var active = option == current;
                var button = new Button
                {
                    Content = new TextBlock { Text = option, FontSize = 13, Foreground = Ui.Brush(active ? _palette.PrimaryStrong : _palette.Muted), FontWeight = active ? FontWeights.SemiBold : FontWeights.Normal },
                    Background = active ? Ui.Brush(_palette.Surface) : BrushTransparent(),
                    BorderThickness = new Thickness(0),
                    Height = 26,
                    MinHeight = 0,
                    Padding = new Thickness(12, 0, 12, 0),
                    CornerRadius = new CornerRadius(4),
                };
                var value = option;
                button.Click += (_, _) => changed(value);
                panel.Children.Add(button);
            }
            return border;
        }
        UIElement Switch(bool value, Action<bool> changed)
        {
            var toggle = new ToggleSwitch { IsOn = value, MinWidth = 0, OnContent = "", OffContent = "", Margin = new Thickness(0) };
            toggle.Toggled += (_, _) => changed(toggle.IsOn);
            return toggle;
        }
        UIElement Stepper(double value, Action<double> changed)
        {
            var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
            var minus = Ui.IconButton("\uE738", Loc.T("减小字号"), () => changed(Math.Max(12, value - 1)), _palette.Muted, null, 12, 28, 28);
            var display = new TextBlock { Text = $"{value:0} px", FontSize = 13, Foreground = Ui.Brush(_palette.Text), VerticalAlignment = VerticalAlignment.Center, MinWidth = 44, TextAlignment = TextAlignment.Center };
            var plus = Ui.IconButton("\uE710", Loc.T("增大字号"), () => changed(Math.Min(28, value + 1)), _palette.Muted, null, 12, 28, 28);
            panel.Children.Add(minus);
            panel.Children.Add(display);
            panel.Children.Add(plus);
            return new Border { BorderBrush = Ui.Brush(_palette.Line), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4), Child = panel };
        }
        UIElement Range(double value, double min, double max, double step, Action<double> changed)
        {
            var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10, VerticalAlignment = VerticalAlignment.Center, MinWidth = 230 };
            var output = new TextBlock { Text = step < 1 ? $"{value:0.0}" : $"{value:0}", FontSize = 11, Foreground = Ui.Brush(_palette.Muted), MinWidth = 36, TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
            var slider = new Slider
            {
                Minimum = min,
                Maximum = max,
                StepFrequency = step,
                Value = value,
                Width = 170,
                Foreground = Ui.Brush(_palette.Primary),
                VerticalAlignment = VerticalAlignment.Center,
            };
            slider.ValueChanged += (_, _) =>
            {
                var rounded = Math.Round(slider.Value / step) * step;
                output.Text = step < 1 ? $"{rounded:0.0}" : $"{rounded:0}";
                changed(rounded);
            };
            panel.Children.Add(slider);
            panel.Children.Add(output);
            return panel;
        }

        // 外观
        var appearance = new StackPanel();
        var themeOptions = new[] { "light", "dark", "system" };
        var themeLabels = new[] { Loc.T("浅色"), Loc.T("深色"), Loc.T("跟随系统") };
        var themeIndex = Array.IndexOf(themeOptions, _state.Prefs.Theme);
        if (themeIndex < 0) themeIndex = 2;
        appearance.Children.Add(Row(Loc.T("主题"), Loc.T("浅色、深色，或跟随系统的外观"), Segmented(themeLabels, themeLabels[themeIndex], label =>
        {
            _state.Prefs.Theme = themeOptions[Array.IndexOf(themeLabels, label)];
            _state.SavePreferences();
        })).Children[0]);
        appearance.Children.Add(Row(Loc.T("界面语言"), Loc.T("设置、菜单与提示文字"), Segmented(new[] { Loc.T("中文"), "English" }, _state.Prefs.Language == "en" ? "English" : Loc.T("中文"), label =>
        {
            var language = label == "English" ? "en" : "zh-CN";
            Loc.Language = language;
            _state.Prefs.Language = language;
            _state.SavePreferences();
        })).Children[0]);
        Section(Loc.T("外观"), "appearance", CardWithRows(appearance));

        // 阅读
        var reading = new StackPanel();
        var fontNames = new[] { Loc.T("雅黑"), Loc.T("宋体"), Loc.T("黑体"), Loc.T("楷体"), Loc.T("等宽") };
        var fontValues = new[] { "sans", "song", "hei", "kai", "mono" };
        var currentFont = string.IsNullOrEmpty(_state.Prefs.FontFamily) ? "song" : _state.Prefs.FontFamily;
        var fontIndex = Array.IndexOf(fontValues, currentFont);
        if (fontIndex < 0) fontIndex = 1;
        reading.Children.Add(Row(Loc.T("正文字体"), Loc.T("标题层级不随字体变化"), Segmented(fontNames, fontNames[fontIndex], label =>
        {
            _state.Prefs.FontFamily = fontValues[Array.IndexOf(fontNames, label)];
            _state.SavePreferences();
        })).Children[0]);
        reading.Children.Add(Row(Loc.T("字号"), Loc.T("正文与界面文字同步缩放"), Stepper(_state.Prefs.FontSize, value =>
        {
            _state.Prefs.FontSize = value;
            _state.SavePreferences();
        })).Children[0]);
        reading.Children.Add(Row(Loc.T("行距"), Loc.T("段内行与行的距离"), Range(_state.Prefs.LineHeight, 1.4, 2.2, 0.1, value =>
        {
            _state.Prefs.LineHeight = value;
            SavePreferencesDebounced();
        })).Children[0]);
        reading.Children.Add(Row(Loc.T("内容宽度"), Loc.T("正文最大宽度；铺满窗口时跟随侧栏后的可用空间"), Range(_state.Prefs.ContentWidth, 600, 1200, 40, value =>
        {
            _state.Prefs.ContentWidth = value;
            SavePreferencesDebounced();
        })).Children[0]);
        reading.Children.Add(Row(Loc.T("代码高亮"), Loc.T("关闭后代码块保持等宽与缩进，只显示正文色"), Switch(_state.Prefs.CodeHighlight, value =>
        {
            _state.Prefs.CodeHighlight = value;
            _state.SavePreferences();
        })).Children[0]);
        Section(Loc.T("阅读"), "reading", CardWithRows(reading));

        // 通用
        var general = new StackPanel();
        general.Children.Add(Row(Loc.T("自动检查更新"), Loc.T("启动后每天最多检查一次"), Switch(_state.Prefs.AutoCheckUpdates, value =>
        {
            _state.Prefs.AutoCheckUpdates = value;
            _state.SavePreferences();
        })).Children[0]);
        general.Children.Add(Row(Loc.T("记住窗口位置与大小"), Loc.T("下次打开时恢复上次的窗口"), Switch(_windowState.Remember, value =>
        {
            _windowState.Remember = value;
            SaveWindowState();
        })).Children[0]);
        Section(Loc.T("通用"), "general", CardWithRows(general));

        // 关于
        var about = new StackPanel();
        var check = Ui.TextButton(Loc.T("检查更新"), () => _ = CheckForUpdatesAsync(true), _palette.Text, _palette.Surface, _palette.Line, 13, 32, 12);
        about.Children.Add(Row("LiteMD 0.1.0", Loc.T("Rust 内核 · 轻量级 Markdown 阅读器"), check).Children[0]);
        Section(Loc.T("关于"), "about", CardWithRows(about));
        var footnote = new Grid { Margin = new Thickness(0, 20, 0, 0) };
        footnote.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        footnote.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        footnote.Children.Add(new TextBlock { Text = Loc.T("✓ 更改会自动保存到本机"), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) });
        var noCloud = new TextBlock { Text = Loc.T("无账户 · 无云端"), FontSize = 11, Foreground = Ui.Brush(_palette.Muted) };
        Grid.SetColumn(noCloud, 1);
        footnote.Children.Add(noCloud);
        main.Children.Add(footnote);
    }

    private void SavePreferencesDebounced()
    {
        _prefsSavePending = true;
        if (_prefsTimer is null)
        {
            _prefsTimer = DispatcherQueue.CreateTimer();
            _prefsTimer.Interval = TimeSpan.FromMilliseconds(300);
            _prefsTimer.IsRepeating = false;
            _prefsTimer.Tick += (_, _) =>
            {
                if (!_prefsSavePending) return;
                _prefsSavePending = false;
                _state.SavePreferences();
            };
        }
        _prefsTimer.Stop();
        _prefsTimer.Start();
    }

    private bool _prefsSavePending;
    private DispatcherQueueTimer? _prefsTimer;

    // ── 阅读进度与滚动 ─────────────────────────────────────────
    private double CurrentPercent()
    {
        if (_state.Meta is null) return 0;
        var saved = _state.ProgressFor(_state.Meta.Id);
        if (_readerScroll.ScrollableHeight <= 0) return saved;
        return Math.Clamp(_readerScroll.VerticalOffset / _readerScroll.ScrollableHeight * 100.0, 0, 100);
    }

    private void OnReaderScrolled(object? sender, ScrollViewerViewChangedEventArgs e)
    {
        if (_restoring) return;
        RenderVisibleWindow();
        var percent = _readerScroll.ScrollableHeight > 0
            ? Math.Clamp(_readerScroll.VerticalOffset / _readerScroll.ScrollableHeight * 100.0, 0, 100)
            : 100.0;
        var now = Environment.TickCount64;
        if (!e.IsIntermediate || now - _lastScrollUiMs >= 60)
        {
            _lastScrollUiMs = now;
            UpdateProgressLabels(percent);
            UpdateCurrentAnchor();
        }
        if (_state.Meta is null) return;
        _lastScrollSavePercent = percent;
        if (_progressTimer is null)
        {
            _progressTimer = DispatcherQueue.CreateTimer();
            _progressTimer.Interval = TimeSpan.FromMilliseconds(600);
            _progressTimer.IsRepeating = false;
            _progressTimer.Tick += (_, _) =>
            {
                if (_state.Meta is null) return;
                if (Math.Abs(_lastScrollSavePercent - _savedPercentAtRestore) < 0.5 && _lastSavedAnchor == _currentAnchor) return;
                _savedPercentAtRestore = _lastScrollSavePercent;
                _lastSavedAnchor = _currentAnchor;
                _state.SaveProgress(_currentAnchor, _readerScroll.VerticalOffset, _lastScrollSavePercent);
            };
        }
        _progressTimer.Stop();
        _progressTimer.Start();
    }

    private double _savedPercentAtRestore;

    private void UpdateProgressLabels(double percent)
    {
        if (_progressLabel is not null) _progressLabel.Text = $"{percent:0}%";
        if (_progressBar is not null) _progressBar.Value = percent;
        if (_statusRead is not null) _statusRead.Text = Loc.F("已读 {0:0}%", percent);
    }

    private void UpdateCurrentAnchor()
    {
        if (_layout == IntPtr.Zero || _state.Outline.Count == 0) return;
        var offset = Math.Max(0, _readerScroll.VerticalOffset - HeaderOffset() + 60);
        var bodyIndex = LayoutBodyIndexAtOffset(offset);
        var section = _state.SectionForBlock(_bodyStart + bodyIndex);
        var best = section?.Anchor;
        if (best == _currentAnchor) return;
        _currentAnchor = best;
        foreach (var (anchor, button) in _tocButtons)
        {
            var active = anchor == _currentAnchor;
            button.Background = active ? Ui.Brush(_palette.PrimarySoft) : BrushTransparent();
            if (button.Content is TextBlock text)
            {
                text.Foreground = Ui.Brush(active ? _palette.PrimaryStrong : _palette.Muted);
                text.FontWeight = active ? FontWeights.SemiBold : FontWeights.Normal;
            }
        }
    }

    private void ScrollToAnchor(string anchor)
    {
        if (_state.BlockIndexForAnchor(anchor) is { } block)
        {
            ScrollToBlock(block);
            return;
        }
        if (_anchors.TryGetValue(anchor, out var element))
        {
            var y = element.TransformToVisual(_articleHost).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
            _restoring = true;
            _readerScroll.ChangeView(null, Math.Max(0, y - 20), null, true);
            DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
            {
                _restoring = false;
                RenderVisibleWindow(force: true);
                UpdateCurrentAnchor();
            });
        }
    }

    private void ApplyPendingScroll(double? offsetOverride = null, bool finishDeferredRestore = false)
    {
        if (_state.Meta is null) return;
        var restore = _state.PendingRestore;
        _restoring = true;
        DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
        {
            try
            {
                if (offsetOverride is { } offset)
                {
                    _readerScroll.ChangeView(null, offset, null, true);
                }
                else if (restore?.Anchor is not null && _state.BlockIndexForAnchor(restore.Anchor) is { } blockIndex)
                {
                    _readerScroll.ChangeView(null, Math.Max(0, BlockOffset(blockIndex)), null, true);
                }
                else if (restore?.Anchor is not null && _anchors.TryGetValue(restore.Anchor, out var element))
                {
                    var y = element.TransformToVisual(_articleHost).TransformPoint(new Windows.Foundation.Point(0, 0)).Y;
                    _readerScroll.ChangeView(null, Math.Max(0, y - 20), null, true);
                }
                else if (restore is { ScrollTop: > 0 })
                {
                    _readerScroll.ChangeView(null, restore.ScrollTop, null, true);
                }
            }
            finally
            {
                DispatcherQueue.TryEnqueue(Microsoft.UI.Dispatching.DispatcherQueuePriority.Low, () =>
                {
                    _restoring = false;
                    RenderVisibleWindow(force: true);
                    UpdateCurrentAnchor();
                    if (finishDeferredRestore) _state.CompleteRestore();
                });
            }
        });
    }

    // ── 操作 ───────────────────────────────────────────────────
    private async void PickAndOpen()
    {
        try
        {
            var picker = new Windows.Storage.Pickers.FileOpenPicker
            {
                SuggestedStartLocation = Windows.Storage.Pickers.PickerLocationId.DocumentsLibrary,
                CommitButtonText = Loc.T("打开"),
            };
            picker.FileTypeFilter.Add(".md");
            picker.FileTypeFilter.Add(".markdown");
            picker.FileTypeFilter.Add(".txt");
            InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
            var file = await picker.PickSingleFileAsync();
            if (file is not null) OpenFile(file.Path);
        }
        catch (Exception ex)
        {
            ShowInfo(Loc.T("无法打开文件"), ex.Message);
        }
    }

    private bool IsMarkdownPath(string path) =>
        path.EndsWith(".md", StringComparison.OrdinalIgnoreCase) ||
        path.EndsWith(".markdown", StringComparison.OrdinalIgnoreCase) ||
        path.EndsWith(".txt", StringComparison.OrdinalIgnoreCase);

    public void OpenFromExternal(string? path)
    {
        if (AppWindow.Presenter is OverlappedPresenter presenter &&
            presenter.State == OverlappedPresenterState.Minimized)
        {
            presenter.Restore();
        }
        Activate();
        if (!string.IsNullOrWhiteSpace(path) && File.Exists(path) && IsMarkdownPath(path))
        {
            OpenFile(path);
        }
    }

    private void OpenFile(string path)
    {
        try
        {
            _settingsOpen = false;
            _searchOpen = false;
            _resetScrollOnNextRoot = true;
            _state.OpenDocument(path);
            _currentAnchor = null;
            _currentResult = -1;
            _savedPercentAtRestore = -1;
            _palette = Palette.Resolve(_state.Prefs.Theme, IsSystemDark());
            BuildRoot();
            ApplyPendingScroll();
            Title = _state.Meta is null ? "LiteMD" : $"{_state.Meta.Title} — LiteMD";
        }
        catch (Exception ex)
        {
            ShowInfo(Loc.T("无法打开文件"), Loc.F("文件：{0}\n\n{1}", path, ex.Message));
        }
    }

    private async void OnDrop(object sender, DragEventArgs e)
    {
        try
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
            var items = await e.DataView.GetStorageItemsAsync();
            var file = items.OfType<StorageFile>().FirstOrDefault(item => IsMarkdownPath(item.Path));
            if (file is not null) OpenFile(file.Path);
        }
        catch (Exception ex)
        {
            ShowInfo(Loc.T("无法打开文件"), ex.Message);
        }
    }

    private void AddBookmark()
    {
        if (_state.Meta is null) return;
        var title = CurrentSectionTitle();
        var percent = CurrentPercent();
        _state.AddBookmark(title, _currentAnchor, percent);
        _tab = "mark";
        BuildRoot();
    }

    private string CurrentSectionTitle()
    {
        if (_currentAnchor is not null)
        {
            var blockIndex = _state.BlockIndexForAnchor(_currentAnchor);
            var match = blockIndex is null ? null : _state.SectionForBlock(blockIndex.Value);
            if (match is not null && !string.IsNullOrWhiteSpace(match.Title)) return match.Title;
        }
        if (_state.Outline.Count > 0) return _state.Outline[0].Title;
        return _state.Meta?.Title ?? Loc.T("未命名书签");
    }

    private void ToggleTheme()
    {
        _state.Prefs.Theme = _palette.IsDark ? "light" : "dark";
        _palette = Palette.Resolve(_state.Prefs.Theme, IsSystemDark());
        _state.SavePreferences();
    }

    private void ShowInfo(string title, string message) => _ = ShowInfoAsync(title, message);

    private async Task ShowInfoAsync(string title, string message)
    {
        try
        {
            var dialog = new ContentDialog
            {
                Title = title,
                Content = new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap, FontSize = 13 },
                CloseButtonText = Loc.T("好"),
                XamlRoot = _root.XamlRoot,
            };
            await dialog.ShowAsync();
        }
        catch { }
    }

    private static string FormatSize(ulong size)
    {
        if (size < 1024) return $"{size} B";
        if (size < 1024 * 1024) return $"{size / 1024.0:0.0} KB";
        return $"{size / (1024.0 * 1024.0):0.0} MB";
    }

    private static string GetString(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? ""
            : "";
}
