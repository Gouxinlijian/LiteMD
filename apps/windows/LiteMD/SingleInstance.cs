using System.IO;
using System.IO.Pipes;
using System.Text;
using Microsoft.UI.Dispatching;

namespace LiteMD;

/// <summary>命名管道单实例：第二个进程把待打开的文件路径交给已运行的窗口。</summary>
internal sealed class SingleInstance : IDisposable
{
    private const string MutexName = @"Local\LiteMD.SingleInstance";
    private const string PipeName = "LiteMD.OpenFile";
    private readonly Mutex _mutex;
    private readonly CancellationTokenSource _cts = new();
    private readonly bool _primary;

    public SingleInstance()
    {
        _mutex = new Mutex(initiallyOwned: false, name: MutexName, out var createdNew);
        _primary = createdNew;
    }

    public bool IsPrimary => _primary;

    public void StartServer(DispatcherQueue queue)
    {
        if (!_primary) return;
        _ = Task.Run(() => ListenAsync(queue));
    }

    private async Task ListenAsync(DispatcherQueue queue)
    {
        while (!_cts.IsCancellationRequested)
        {
            try
            {
                await using var server = new NamedPipeServerStream(
                    PipeName,
                    PipeDirection.In,
                    1,
                    PipeTransmissionMode.Byte,
                    PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly);
                await server.WaitForConnectionAsync(_cts.Token).ConfigureAwait(false);
                using var reader = new StreamReader(server, Encoding.UTF8);
                var message = await reader.ReadLineAsync(_cts.Token).ConfigureAwait(false);
                queue.TryEnqueue(() => App.ActivateFromOtherInstance(message));
            }
            catch (OperationCanceledException)
            {
                break;
            }
            catch (ObjectDisposedException)
            {
                break;
            }
            catch (IOException)
            {
                // 下一个循环重建管道。
            }
            catch (UnauthorizedAccessException)
            {
                // 其他用户会话无法使用当前用户的管道，保持重试即可。
            }
        }
    }

    public bool SendToPrimary(string? path)
    {
        if (_primary) return false;
        var deadline = Environment.TickCount64 + 5000;
        while (Environment.TickCount64 < deadline)
        {
            try
            {
                using var client = new NamedPipeClientStream(
                    ".",
                    PipeName,
                    PipeDirection.Out,
                    PipeOptions.CurrentUserOnly);
                client.Connect(800);
                using var writer = new StreamWriter(client, new UTF8Encoding(false)) { AutoFlush = true };
                writer.WriteLine(path ?? "");
                return true;
            }
            catch (TimeoutException)
            {
                Thread.Sleep(120);
            }
            catch (IOException)
            {
                Thread.Sleep(120);
            }
            catch (UnauthorizedAccessException)
            {
                Thread.Sleep(120);
            }
        }
        return false;
    }

    public void Dispose()
    {
        _cts.Cancel();
        _mutex.Dispose();
    }
}
