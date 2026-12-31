using System.Text.Json.Serialization;

namespace EODCreationKit.Bridge;

/// ledger: EOD-LIVE-MP-01
public enum LobbyStage
{
    Opening,
    Waiting,
    Racing,
    Failed,
}

public sealed record LobbyPlayer(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("me")] bool Me,
    [property: JsonPropertyName("host")] bool Host,
    [property: JsonPropertyName("ready")] bool Ready,
    [property: JsonPropertyName("ping_ms")] int PingMs,
    [property: JsonPropertyName("waits_for_next_race")] bool WaitsForNextRace,
    [property: JsonPropertyName("edits_shown")] uint? EditsShown,
    [property: JsonPropertyName("edits_refused")] uint EditsRefused
)
{
    public string DisplayName => Me ? $"{Name} (you)" : Name;

    public string Note(uint edits, bool hosting)
    {
        if (Host) return "Director";
        if (WaitsForNextRace) return "Joins the next race";
        if (!hosting) return Ready ? "Ready" : "Getting ready";
        if (EditsShown is not uint shown) return "Needs a newer game to see edits";
        if (EditsRefused > 0) return $"Misses {EditsRefused} edits";
        if (edits > 0 && shown < edits) return $"Receiving edits, {(int)shown * 100 / (int)edits} %";
        return PingMs > 0 ? $"{PingMs} ms" : (Ready ? "Ready" : "Getting ready");
    }
}

public sealed record LobbyStatus(
    [property: JsonPropertyName("stage")] LobbyStage Stage,
    [property: JsonPropertyName("hosting")] bool Hosting,
    [property: JsonPropertyName("code")] string Code,
    [property: JsonPropertyName("invite_link")] string InviteLink,
    [property: JsonPropertyName("track")] string Track,
    [property: JsonPropertyName("can_start")] bool CanStart,
    [property: JsonPropertyName("edits")] uint Edits,
    [property: JsonPropertyName("players")] List<LobbyPlayer> Players,
    [property: JsonPropertyName("message")] string Message
);
