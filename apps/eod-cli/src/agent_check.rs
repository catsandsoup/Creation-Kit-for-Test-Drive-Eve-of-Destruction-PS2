//! `agent-check`: an assistant's helper program edits a track in a real running game, and the
//! results are read back from the game. With `--ask claude` the person's own assistant does a job.

use crate::live_edit_smoke::Session;
use anyhow::{ensure, Context, Result};
use eod_bridge::{AgentChat, AgentDesk, AgentOp, AgentProvider, AgentStatus, EodSupervisor, Who};
use eod_core::StudioState;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The helper as an assistant sees it.
struct Helper {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    asked: u64,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Helper {
    fn start(program: &Path, socket: &Path) -> Result<Self> {
        let mut child = Command::new(program).arg("--socket").arg(socket).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (to, from) = (child.stdin.take().context("no stdin")?, child.stdout.take().context("no stdout")?);
        Ok(Self { child, to, from: BufReader::new(from), asked: 0 })
    }

    fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        self.asked += 1;
        writeln!(self.to, "{}", json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params}))?;
        let mut line = String::new();
        self.from.read_line(&mut line)?;
        let mut reply: Value = serde_json::from_str(&line)?;
        ensure!(reply["id"] == self.asked, "an answer to something else: {reply}");
        ensure!(reply["error"].is_null(), "{method}: {}", reply["error"]);
        Ok(reply["result"].take())
    }

    fn call(&mut self, name: &str, arguments: Value) -> Result<(Value, Value)> {
        let result = self.ask("tools/call", json!({"name": name, "arguments": arguments}))?;
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        ensure!(result["isError"] == false, "{name}: {text}");
        Ok((serde_json::from_str(text).unwrap_or_else(|_| json!(text)), result["content"][1].clone()))
    }

    fn refusal(&mut self, name: &str, arguments: Value) -> Result<String> {
        let result = self.ask("tools/call", json!({"name": name, "arguments": arguments}))?;
        ensure!(result["isError"] == true, "{name} accepted {arguments}");
        Ok(result["content"][0]["text"].as_str().unwrap_or_default().to_string())
    }
}

/// The open editor without its window.
struct Desk {
    chat: AgentChat,
    studio: Arc<Mutex<StudioState>>,
    _game: Arc<Mutex<EodSupervisor>>,
}

impl Desk {
    fn open(dir: &Path, port: u16) -> Result<Self> {
        let Session { studio, game, .. } = Session::start(dir.join("project"), port)?;
        let (studio, game) = (Arc::new(studio), Arc::new(Mutex::new(game)));
        let sync = game.lock().expect("game").sync_whole_scene(&studio).map_err(anyhow::Error::msg)?;
        ensure!(sync.failed_count == 0, "scene sync failed: {:?}", sync.problems);
        let desk = AgentDesk::new(Arc::clone(&studio), Arc::clone(&game));
        let chat = AgentChat::at(desk, dir.join("home"), dir.join("work"), dir.join("s.sock"));
        chat.run(AgentOp::Listen).map_err(anyhow::Error::msg)?;
        Ok(Self { chat, studio, _game: game })
    }
}

pub fn cmd_agent_check(args: &[String]) -> Result<()> {
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let dir = PathBuf::from(flag("--dir").context("missing required flag `--dir`")?);
    let port: u16 = flag("--port").context("missing required flag `--port`")?.parse()?;
    let desk = Desk::open(&dir, port)?;
    let report = match flag("--ask") {
        None => tools(&desk, &dir)?,
        Some(who) => {
            let provider: AgentProvider = serde_json::from_value(json!(who)).context("--ask takes claude_code or codex")?;
            let text = flag("--prompt").context("missing required flag `--prompt`")?;
            ask(&desk, provider, text, flag("--file").map(PathBuf::from).into_iter().collect(), &dir)?
        }
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn tools(desk: &Desk, dir: &Path) -> Result<Value> {
    let helper_name = if cfg!(windows) { "eod-kit-mcp.exe" } else { "eod-kit-mcp" };
    let program = std::env::current_exe()?.with_file_name(helper_name);
    let mut helper = Helper::start(&program, &dir.join("s.sock"))?;
    helper.ask("initialize", json!({"protocolVersion": "2025-06-18"}))?;
    let list = helper.ask("tools/list", json!({}))?;
    let count = list["tools"].as_array().map_or(0, Vec::len);
    ensure!(count > 60, "only {count} tools");

    let (status, _) = helper.call("track_status", json!({}))?;
    ensure!(status["game"]["running"] == true, "the game is not seen: {status}");
    let (found, _) = helper.call("find_assets", json!({"search": "cone"}))?;
    let key = found["assets"][0]["key"].as_str().context("no cone in the library")?.to_string();
    let (_, picture) = helper.call("asset_picture", json!({"asset_key": key}))?;
    ensure!(picture["mimeType"] == "image/png", "the library shows no picture");

    // Three cones in a row on the ground, as one step.
    let camera = status["game"]["camera"].clone();
    let (x, z) = (camera[0].as_f64().context("no camera")? as f32, camera[2].as_f64().context("no camera")? as f32);
    let points: Vec<[f32; 2]> = (0..3).map(|n| [x + 3.0 * n as f32, z]).collect();
    let (ground, _) = helper.call("ground_height", json!({"points": points}))?;
    let row: Vec<Value> = ground.as_array().context("no heights")?.iter().map(|g| json!({
        "tool": "spawn_entity",
        "arguments": {"name": "Agent Cone", "kind": "asset_prop", "layer": "chaos", "asset_key": key, "transform": {"position": g["position"]}}
    })).collect();
    let steps = || desk.studio.lock().expect("studio").undo_mark();
    let before = steps();
    let start = Instant::now();
    let (made, _) = helper.call("edit_many", json!({"edits": row}))?;
    let edit_ms = start.elapsed().as_millis();
    ensure!(steps() == before + 1, "a group is not one step to undo");
    let ids = made["new_objects"].as_array().context("no new objects")?.clone();
    ensure!(ids.len() == 3, "{made}");
    let mut stands = Vec::new();
    for (id, place) in ids.iter().zip(ground.as_array().into_iter().flatten()) {
        let (size, _) = helper.call("object_size", json!({"entity_id": id}))?;
        let gap = size["min"][1].as_f64().context("no size")? - place["position"][1].as_f64().context("no ground")?;
        ensure!(gap.abs() < 0.25, "a cone hangs {gap:.2} m off the ground");
        stands.push(gap);
    }
    let (_, picture) = helper.call("look", json!({"entity_id": ids[1]}))?;
    let png = picture["data"].as_str().context("no picture of the game")?.len();

    // One bad edit in a group leaves nothing behind.
    let mixed = json!({"edits": [row[0], {"tool": "delete_entity", "arguments": {"entity_id": 99_999_999}}]});
    let why = helper.refusal("edit_many", mixed)?;
    ensure!(why.contains("Nothing was changed"), "{why}");
    ensure!(steps() == before + 1, "a failed group left a step to undo");
    helper.refusal("spawn_entity", json!({"name": "x", "kind": "asset_prop", "layer": "chaos", "asset_key": "univ/TRK/NOWHERE/graf_0x1"}))?;
    helper.refusal("remove_project_to_trash", json!({"bundle_dir": dir}))?;
    helper.refusal("no_such_tool", json!({}))?;

    helper.call("undo", json!({}))?;
    while steps() > before {
        helper.call("undo", json!({}))?;
    }
    let gone = helper.refusal("object_size", json!({"entity_id": ids[0]}))?;
    let done = desk.chat.run(AgentOp::Status { seen: None }).map_err(anyhow::Error::msg)?;
    let log = done.items.unwrap_or_default();
    ensure!(log.iter().any(|i| i.who == Who::Action) && log.iter().any(|i| i.who == Who::FailedAction), "the chat shows nothing: {log:?}");
    Ok(json!({"ok": true, "tools": count, "edit_ms": edit_ms, "off_the_ground_m": stands, "picture_bytes": png, "after_undo": gone}))
}

fn ask(desk: &Desk, provider: AgentProvider, text: String, files: Vec<PathBuf>, dir: &Path) -> Result<Value> {
    let run = |op| desk.chat.run(op).map_err(anyhow::Error::msg);
    let start = Instant::now();
    run(AgentOp::Send { provider, text, files, selected: None })?;
    let mut first_words = None;
    let done: AgentStatus = loop {
        std::thread::sleep(Duration::from_millis(100));
        let now = run(AgentOp::Status { seen: None })?;
        let items = now.items.as_deref().unwrap_or_default();
        if first_words.is_none() && items.iter().any(|i| i.who == Who::Assistant) {
            first_words = Some(start.elapsed().as_millis());
        }
        if !now.busy {
            break now;
        }
        ensure!(start.elapsed() < Duration::from_secs(600), "no answer in 10 minutes: {items:?}");
    };
    let photo = desk.chat.desk().call("look", &json!({}));
    if let Some(png) = photo.png {
        std::fs::write(dir.join("after.png"), png)?;
    }
    let steps = done.undoable;
    let undone = if steps > 0 { Some(run(AgentOp::UndoChanges)?.undoable) } else { None };
    Ok(json!({"ok": true, "ms": start.elapsed().as_millis(), "first_words_ms": first_words, "chat": done.items, "steps": steps, "left_after_undo": undone}))
}
