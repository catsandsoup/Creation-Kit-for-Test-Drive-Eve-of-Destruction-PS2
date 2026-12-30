//! The Director Lobby (`EOD-LIVE-MP-01`): the game's own online play, with this editor's game as
//! the host. Friends join with the ordinary game and a garage code, and the host's game passes
//! every accepted edit on to them.

use crate::launch_env::event_for;
use crate::live_link::{LiveLinkClient, SimMode};
use crate::supervisor::{EodSupervisor, LiveSessionStatus};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

const INVITE_PAGE: &str = "https://catsandsoup.github.io/eod-mods/join/#";
const ANSWER: Duration = Duration::from_millis(400);

/// What the lobby panel can ask for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum LobbyOp {
    /// Opens a lobby on the project's track. `cars` counts everybody, computer drivers included.
    Host { cars: u8, laps: u8 },
    /// Joins a friend's lobby as a driver.
    Join { code: String },
    Start,
    EndRace,
    Leave,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LobbyPlayer {
    pub name: String,
    pub me: bool,
    pub host: bool,
    pub ready: bool,
    pub ping_ms: i64,
    pub waits_for_next_race: bool,
    /// The host's edits this player's game shows; none when their game is too old to show any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edits_shown: Option<u32>,
    #[serde(default)]
    pub edits_refused: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LobbyStage {
    /// The game is still starting, or looking for the lobby.
    #[default]
    Opening,
    Waiting,
    Racing,
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LobbyStatus {
    pub stage: LobbyStage,
    pub hosting: bool,
    pub code: String,
    pub invite_link: String,
    pub track: String,
    pub can_start: bool,
    /// Edits made so far; compare with each player's `edits_shown`.
    pub edits: u32,
    pub players: Vec<LobbyPlayer>,
    pub message: String,
}

/// A lobby this editor's game is in, or on its way into.
#[derive(Debug, Clone)]
pub struct Lobby {
    plan: Plan,
    /// The game has been in the lobby; leaving it again means it is over.
    entered: bool,
    set_up: bool,
    status: LobbyStatus,
}

#[derive(Debug, Clone)]
enum Plan {
    Host { track: String, cars: u8, laps: u8 },
    Join { code: String },
}

impl Lobby {
    pub fn host(environment: &str, cars: u8, laps: u8) -> Self {
        let track = environment.trim().to_ascii_uppercase();
        Self::new(Plan::Host { track, cars: cars.clamp(1, 16), laps: laps.clamp(1, 50) })
    }

    pub fn join(code: &str) -> Result<Self, String> {
        Ok(Self::new(Plan::Join { code: clean_code(code)? }))
    }

    fn new(plan: Plan) -> Self {
        let status = LobbyStatus { hosting: matches!(plan, Plan::Host { .. }), ..Default::default() };
        Self { plan, entered: false, set_up: false, status }
    }

    pub fn is_host(&self) -> bool {
        self.status.hosting
    }

    pub fn status(&self) -> &LobbyStatus {
        &self.status
    }

    /// Asks the game where it stands and takes the next step into the lobby.
    pub(crate) fn poll(&mut self, client: &mut LiveLinkClient) {
        let Ok(reply) = client.send_request(&json!({"cmd": "online.state"}), ANSWER) else { return };
        if reply["ok"].as_bool() == Some(false) {
            self.fail(text(&reply, "error"));
            return;
        }
        self.read(&reply["online"]);
        if let Some(request) = self.next_step(&reply["online"]) {
            // A game that is still loading refuses; the next poll asks again.
            let done = request_online(client, &request);
            self.set_up |= self.entered && done.is_ok();
        }
    }

    fn next_step(&self, online: &Value) -> Option<Value> {
        let phase = online["phase"].as_str().unwrap_or("");
        match (&self.plan, phase) {
            _ if self.status.stage == LobbyStage::Failed => None,
            (Plan::Host { .. }, "offline") => Some(json!({"do": "host"})),
            (Plan::Join { code }, "offline") => Some(json!({"do": "join", "code": code})),
            _ if self.set_up => None,
            (Plan::Host { track, cars, laps }, "lobby") => {
                Some(json!({"do": "setup", "track": track, "event": event_for(track), "ai_bots": cars, "laps": laps}))
            }
            (Plan::Join { .. }, "lobby") => Some(json!({"do": "ready"})),
            _ => None,
        }
    }

    fn read(&mut self, online: &Value) {
        let phase = online["phase"].as_str().unwrap_or("");
        let error = text(online, "error");
        self.status.stage = match phase {
            "lobby" => LobbyStage::Waiting,
            "loading" | "waiting_for_start" | "racing" | "results" => LobbyStage::Racing,
            "error" | "disconnected" => LobbyStage::Failed,
            _ if self.entered || !error.is_empty() => LobbyStage::Failed,
            _ => LobbyStage::Opening,
        };
        self.entered |= matches!(self.status.stage, LobbyStage::Waiting | LobbyStage::Racing);
        if self.status.stage == LobbyStage::Failed {
            self.fail(error);
            return;
        }
        let s = &mut self.status;
        s.code = text(online, "code");
        s.invite_link = if s.code.is_empty() { String::new() } else { format!("{INVITE_PAGE}{}", s.code) };
        s.track = text(online, "track");
        s.can_start = online["can_start"].as_bool() == Some(true);
        s.message = error;
        let edits = &online["edits"];
        s.edits = count(edits, "newest");
        let rows: Vec<&Value> = edits["players"].as_array().into_iter().flatten().collect();
        s.players = online["players"].as_array().into_iter().flatten().map(|p| {
            let name = text(p, "name");
            let row = rows.iter().find(|r| r["name"].as_str() == Some(&name));
            LobbyPlayer {
                me: p["me"].as_bool() == Some(true),
                host: p["host"].as_bool() == Some(true),
                ready: p["ready"].as_bool() == Some(true),
                ping_ms: p["ping_ms"].as_i64().unwrap_or(0),
                waits_for_next_race: p["waits_for_next_race"].as_bool() == Some(true),
                edits_shown: row.filter(|r| r["answers"].as_bool() == Some(true)).map(|r| count(r, "applied")),
                edits_refused: row.map_or(0, |r| count(r, "refused")),
                name,
            }
        }).collect();
    }

    fn fail(&mut self, why: String) {
        self.status.stage = LobbyStage::Failed;
        self.status.players.clear();
        self.status.can_start = false;
        self.status.message = if why.is_empty() { "The lobby has closed.".into() } else { why };
    }
}

impl EodSupervisor {
    /// Runs one button of the lobby panel. Opening and leaving a lobby start the game over.
    pub fn run_lobby(&mut self, op: LobbyOp, environment: &str) -> Result<LiveSessionStatus, String> {
        let lobby = match op {
            LobbyOp::Host { cars, laps } => Some(Lobby::host(environment, cars, laps)),
            LobbyOp::Join { code } => Some(Lobby::join(&code)?),
            LobbyOp::Leave => None,
            LobbyOp::Start | LobbyOp::EndRace => {
                let hosting = self.lobby.as_ref().is_some_and(Lobby::is_host);
                if !hosting {
                    return Err("Only the host starts and ends races.".into());
                }
                let what = if op == LobbyOp::Start { "start" } else { "end" };
                let link = self.game_link();
                let mut client = link.lock().map_err(|_| "live client lock poisoned".to_string())?;
                request_online(&mut client, &json!({"do": what}))?;
                drop(client);
                return Ok(self.poll_status());
            }
        };
        if let (None, Some(_)) = (&lobby, &self.lobby) {
            // So the others hear that this player left instead of waiting for them.
            if let Ok(mut client) = self.game_link().lock() {
                let _ = request_online(&mut client, &json!({"do": "leave"}));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        self.lobby = lobby;
        self.sim_mode = self.allowed_mode(if self.lobby.is_some() { SimMode::EditLive } else { SimMode::EditPaused });
        self.relaunch_and_resync(environment)
    }
}

pub(crate) fn request_online(client: &mut LiveLinkClient, what: &Value) -> Result<(), String> {
    let mut request = what.clone();
    request["cmd"] = json!("online.do");
    let reply = client.send_request(&request, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    if reply["ok"].as_bool() == Some(true) {
        return Ok(());
    }
    let error = text(&reply, "error");
    Err(if error.starts_with("Unknown command") {
        "This version of the game has no Director Lobby. Update the game.".into()
    } else {
        error
    })
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}

fn count(v: &Value, key: &str) -> u32 {
    v[key].as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32
}

/// A garage code as people type or paste it: small letters, spaces, or the whole invite link.
/// An address (`192.168.1.20:4777`) is left as it is.
fn clean_code(typed: &str) -> Result<String, String> {
    let last = typed.trim().rsplit(['#', '/']).next().unwrap_or("").trim();
    if last.parse::<std::net::SocketAddr>().is_ok() || last.parse::<std::net::IpAddr>().is_ok() {
        return Ok(last.to_string());
    }
    let code: String = last.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_uppercase();
    let known = |c: char| c.is_ascii_alphanumeric() && !"01OIL".contains(c);
    if code.len() == 5 && code.chars().all(known) {
        return Ok(code);
    }
    Err("A garage code has 5 letters and digits, such as K7RTM.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_found_however_it_was_pasted() {
        for typed in ["k7rtm", " K7R TM ", "https://catsandsoup.github.io/eod-mods/join/#K7RTM", "eod://join/K7RTM"] {
            assert_eq!(clean_code(typed).as_deref(), Ok("K7RTM"), "{typed}");
        }
        assert_eq!(clean_code("192.168.1.20:4777").as_deref(), Ok("192.168.1.20:4777"));
    }

    #[test]
    fn negative_wrong_codes_never_reach_the_game() {
        for typed in ["", "K7RT", "K7RTMM", "K7RT0", "EOD-LIVE-4777", "<K7R>"] {
            assert!(clean_code(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn the_host_is_taken_from_the_menu_into_a_lobby_once() {
        let mut lobby = Lobby::host("afton", 8, 5);
        let offline = json!({"phase": "offline", "error": ""});
        lobby.read(&offline);
        assert_eq!(lobby.status.stage, LobbyStage::Opening);
        assert_eq!(lobby.next_step(&offline).unwrap()["do"], "host");

        let open = json!({"phase": "lobby", "code": "K7RTM", "can_start": true, "track": "Afton",
            "players": [{"name": "Ann", "me": true, "host": true}, {"name": "Ben"}, {"name": "Old"}],
            "edits": {"newest": 7, "players": [{"name": "Ben", "applied": 6, "refused": 1, "answers": true},
                                                {"name": "Old", "applied": 0, "answers": false}]}});
        lobby.read(&open);
        let setup = lobby.next_step(&open).unwrap();
        assert_eq!((setup["do"].as_str(), setup["track"].as_str()), (Some("setup"), Some("AFTON")));
        lobby.set_up = true;
        assert_eq!(lobby.next_step(&open), None);
        let s = lobby.status();
        assert!(s.invite_link.ends_with("#K7RTM") && s.can_start && s.edits == 7);
        assert_eq!((s.players[1].edits_shown, s.players[1].edits_refused), (Some(6), 1));
        assert_eq!((s.players[0].edits_shown, s.players[2].edits_shown), (None, None));
    }

    #[test]
    fn negative_a_lost_or_refused_lobby_is_not_asked_for_again() {
        let mut lobby = Lobby::join("K7RTM").unwrap();
        let refused = json!({"phase": "offline", "error": "Nobody has this garage code"});
        lobby.read(&refused);
        assert_eq!((lobby.status.stage, lobby.next_step(&refused)), (LobbyStage::Failed, None));
        assert_eq!(lobby.status.message, "Nobody has this garage code");

        let mut lobby = Lobby::join("K7RTM").unwrap();
        lobby.read(&json!({"phase": "racing"}));
        assert_eq!(lobby.status.stage, LobbyStage::Racing);
        let gone = json!({"phase": "offline"});
        lobby.read(&gone);
        assert_eq!((lobby.status.stage, lobby.next_step(&gone)), (LobbyStage::Failed, None));
        assert!(!lobby.status.message.is_empty());
    }
}
