using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

/// ledger: PLAT-AGENT-01
public enum AssistantProvider
{
    ClaudeCode,
    Codex,
    Antigravity,
}

public static class AssistantProviderExtensions
{
    public static string WireValue(this AssistantProvider provider) => provider switch
    {
        AssistantProvider.ClaudeCode => "claude_code",
        AssistantProvider.Codex => "codex",
        AssistantProvider.Antigravity => "antigravity",
        _ => "claude_code",
    };

    public static string DisplayName(this AssistantProvider provider) => provider switch
    {
        AssistantProvider.ClaudeCode => "Claude",
        AssistantProvider.Codex => "Codex",
        AssistantProvider.Antigravity => "Antigravity",
        _ => "Claude",
    };
}

public sealed record AssistantApp(
    [property: JsonPropertyName("provider")] AssistantProvider Provider,
    [property: JsonPropertyName("found")] bool Found,
    [property: JsonPropertyName("chats_here")] bool ChatsHere,
    [property: JsonPropertyName("connected")] bool Connected
)
{
    public string DisplayName => Provider.DisplayName();
}

public enum ChatWho
{
    Person,
    Assistant,
    Action,
    Problem,
    FailedAction,
}

public sealed record ChatItem(
    [property: JsonPropertyName("id")] ulong Id,
    [property: JsonPropertyName("who")] ChatWho Who,
    [property: JsonPropertyName("text")] string Text
);

public sealed record AssistantStatus(
    [property: JsonPropertyName("busy")] bool Busy,
    [property: JsonPropertyName("version")] ulong Version,
    [property: JsonPropertyName("items")] List<ChatItem>? Items,
    [property: JsonPropertyName("providers")] List<AssistantApp>? Providers,
    [property: JsonPropertyName("undoable")] ulong Undoable,
    [property: JsonPropertyName("message")] string? Message
);

/// Dedicated background serial worker talking to the assistant in Rust (`eod_studio_agent_json`).
public sealed class AssistantLink
{
    private readonly StudioClient _client;
    private readonly SemaphoreSlim _gate = new(1, 1);

    public AssistantLink(StudioClient client)
    {
        _client = client;
    }

    public async Task<AssistantStatus> RunAsync(string action, Dictionary<string, object?>? fields = null)
    {
        var body = fields is not null
            ? new Dictionary<string, object?>(fields)
            : new Dictionary<string, object?>();
        body["do"] = action;
        string json = StudioJson.SerializeObject(body);

        await _gate.WaitAsync().ConfigureAwait(false);
        try
        {
            return await Task.Run(() => CallNative(json)).ConfigureAwait(false);
        }
        finally
        {
            _gate.Release();
        }
    }

    private AssistantStatus CallNative(string json)
    {
        string raw = NativeMethods.CallJson(NativeMethods.eod_studio_agent_json, _client.Handle, json);
        return StudioClient.DecodeEnvelope<AssistantStatus>(raw);
    }
}
