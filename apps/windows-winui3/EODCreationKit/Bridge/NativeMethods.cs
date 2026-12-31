using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

internal static class StudioJson
{
    public static readonly JsonSerializerOptions Options = CreateOptions();

    private static JsonSerializerOptions CreateOptions()
    {
        var opts = new JsonSerializerOptions
        {
            PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
            WriteIndented = false,
        };
        opts.Converters.Add(new JsonStringEnumConverter(JsonNamingPolicy.SnakeCaseLower));
        return opts;
    }

    public static string SerializeObject(object value) => JsonSerializer.Serialize(value, Options);

    public static T Deserialize<T>(string json) =>
        JsonSerializer.Deserialize<T>(json, Options)
        ?? throw new StudioClientException("Empty JSON payload returned from Rust core.");
}

public sealed class StudioClientException : Exception
{
    public StudioClientException(string message) : base(message) { }
}

internal static class NativeMethods
{
    private const string DllName = "eod_ffi";

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_new();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern void eod_studio_free(IntPtr handle);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_dispatch_json(IntPtr handle, IntPtr cmdJson);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_query_json(IntPtr handle, IntPtr queryJson);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_live_json(IntPtr handle, IntPtr reqJson);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_overlay_json(IntPtr handle, IntPtr reqJson);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_canvas_json(IntPtr handle, IntPtr opJson);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern IntPtr eod_studio_agent_json(IntPtr handle, IntPtr opJson);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    internal static extern void eod_string_free(IntPtr ptr);

    internal static unsafe string CallJson(Func<IntPtr, IntPtr, IntPtr> fn, IntPtr handle, string json)
    {
        byte[] utf8 = Encoding.UTF8.GetBytes(json);
        byte[] terminated = new byte[utf8.Length + 1];
        Buffer.BlockCopy(utf8, 0, terminated, 0, utf8.Length);

        IntPtr respPtr = IntPtr.Zero;
        fixed (byte* p = terminated)
        {
            respPtr = fn(handle, (IntPtr)p);
        }

        if (respPtr == IntPtr.Zero)
        {
            return "{\"ok\":false,\"error\":\"null response from Rust core\"}";
        }

        try
        {
            return Marshal.PtrToStringUTF8(respPtr) ?? "{\"ok\":false,\"error\":\"invalid UTF-8\"}";
        }
        finally
        {
            eod_string_free(respPtr);
        }
    }
}
