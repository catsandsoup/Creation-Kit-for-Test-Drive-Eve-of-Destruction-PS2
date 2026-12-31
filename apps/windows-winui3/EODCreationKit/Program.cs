using System.Runtime.InteropServices;
using EODCreationKit.Bridge;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace EODCreationKit;

/// Custom entry point handling `--qa-smoke` headlessly (FFI + DXGI GPU probe) before XAML startup.
/// ledger: WF2-START-01
public static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Any(a => string.Equals(a, "--qa-smoke", StringComparison.Ordinal)))
        {
            return RunQaSmoke();
        }

        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(_ =>
        {
            var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(context);
            _ = new App();
        });
        return 0;
    }

    private static int RunQaSmoke()
    {
        try
        {
            string gpu = QueryPrimaryDxgiAdapterName().Replace("\"", "'");
            using var client = new StudioClient();
            var task = Task.Run(async () =>
            {
                var retail = await client.DetectRetailAsync();
                var summary = await client.CatalogSummaryAsync();
                return (retail, summary);
            });

            if (!task.Wait(TimeSpan.FromSeconds(5)))
            {
                Console.Error.WriteLine("{\"qa_smoke_ok\":false,\"error\":\"qa-smoke timed out\"}");
                return 1;
            }

            var (retailResult, summaryResult) = task.GetAwaiter().GetResult();
            string discValid = retailResult.DiscValid ? "true" : "false";
            string indexed = summaryResult.Indexed ? "true" : "false";
            Console.Out.WriteLine(
                $"{{\"qa_smoke_ok\":true,\"dxgi_adapter\":\"{gpu}\",\"disc_valid\":{discValid},\"indexed\":{indexed}}}");
            Console.Out.Flush();
            return 0;
        }
        catch (Exception ex)
        {
            string msg = ex.Message.Replace("\"", "'").Replace("\r", " ").Replace("\n", " ");
            Console.Error.WriteLine($"{{\"qa_smoke_ok\":false,\"error\":\"{msg}\"}}");
            Console.Error.Flush();
            return 1;
        }
    }

    [DllImport("dxgi.dll", ExactSpelling = true)]
    private static extern int CreateDXGIFactory1(in Guid riid, out IntPtr ppFactory);

    private static unsafe string QueryPrimaryDxgiAdapterName()
    {
        Guid iid = new("770aae78-f26f-4dba-a829-253c83d1b387"); // IDXGIFactory1
        if (CreateDXGIFactory1(in iid, out IntPtr factory) < 0 || factory == IntPtr.Zero)
        {
            return "Direct3D12 Adapter";
        }
        try
        {
            // IDXGIFactory::EnumAdapters is vtable slot 7; IDXGIAdapter::GetDesc is slot 8.
            IntPtr* vtbl = *(IntPtr**)factory;
            var enumAdapters = (delegate* unmanaged[Stdcall]<IntPtr, uint, IntPtr*, int>)vtbl[7];
            IntPtr adapter = IntPtr.Zero;
            if (enumAdapters(factory, 0, &adapter) >= 0 && adapter != IntPtr.Zero)
            {
                try
                {
                    IntPtr* avtbl = *(IntPtr**)adapter;
                    var getDesc = (delegate* unmanaged[Stdcall]<IntPtr, byte*, int>)avtbl[8];
                    byte* desc = stackalloc byte[320]; // DXGI_ADAPTER_DESC starts with WCHAR Description[128]
                    if (getDesc(adapter, desc) >= 0)
                    {
                        string? name = Marshal.PtrToStringUni((IntPtr)desc);
                        if (!string.IsNullOrWhiteSpace(name)) return name.Trim();
                    }
                }
                finally
                {
                    Marshal.Release(adapter);
                }
            }
            return "Direct3D12 Adapter";
        }
        finally
        {
            Marshal.Release(factory);
        }
    }
}
