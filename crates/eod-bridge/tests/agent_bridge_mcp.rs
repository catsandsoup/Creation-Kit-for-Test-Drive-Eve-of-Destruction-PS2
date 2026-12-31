//! The assistant's door, chat and undo without a game or a real assistant (`PLAT-AGENT-01`).
//! `eod-cli agent-check` does the same against a running game.

use eod_bridge::{mcp_reply, AgentChat, AgentDesk, AgentOp, AgentProvider, AgentStatus, EodSupervisor, Who};
use eod_core::{StudioCommand, StudioState};
use eod_formats::{GameMode, InitialGroundPlanePreset, TrackOrigin, WeatherPreset};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Editor {
    dir: tempfile::TempDir,
    studio: Arc<Mutex<StudioState>>,
    chat: AgentChat,
}

fn dummy_helper_path(dir: &Path) -> PathBuf {
    let p = dir.join(if cfg!(windows) { "dummy-mcp.exe" } else { "dummy-mcp" });
    std::fs::write(&p, b"placeholder").unwrap();
    p
}

fn editor() -> Editor {
    let dir = tempfile::tempdir().unwrap();
    // Any existing file will do: these stand-ins never start their helper.
    std::env::set_var("EOD_KIT_MCP", dummy_helper_path(dir.path()));
    let mut studio = StudioState::new();
    let blank = StudioCommand::CreateProject {
        parent_dir: dir.path().to_path_buf(),
        project_name: "Agent".into(),
        description: String::new(),
        author: "QA".into(),
        version: "1.0.0".into(),
        first_track_name: "Track1".into(),
        game_mode: GameMode::Racing,
        weather: WeatherPreset::BrightDay,
        origin: TrackOrigin::Blank { initial_ground_plane: InitialGroundPlanePreset::Km5 },
    };
    studio.dispatch(blank).unwrap();
    let studio = Arc::new(Mutex::new(studio));
    // A port nobody listens on.
    let game = Arc::new(Mutex::new(EodSupervisor::new(1)));
    let desk = AgentDesk::new(Arc::clone(&studio), game);
    let chat = AgentChat::at(desk, dir.path().join("home"), dir.path().join("work"), dir.path().join("s.sock"));
    chat.run(AgentOp::Listen).unwrap();
    Editor { dir, studio, chat }
}

impl Editor {
    fn call(&self, name: &str, arguments: Value) -> (bool, String) {
        let line = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        let reply = mcp_reply(&line.to_string(), &self.dir.path().join("s.sock")).unwrap();
        let result = &reply["result"];
        (result["isError"] == false, result["content"][0]["text"].as_str().unwrap().to_string())
    }

    fn entities(&self) -> usize {
        self.studio.lock().unwrap().scene().unwrap().entities.len()
    }

    /// A stand-in script for `claude` on Unix (`#!/bin/sh`) or Windows (`.cmd` + PowerShell).
    #[cfg(unix)]
    fn program(&self, unix_script: &str, _win_ps: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = self.dir.path().join("claude");
        std::fs::write(&path, format!("#!/bin/sh\ncat > prompt.txt\n{unix_script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(windows)]
    fn program(&self, _unix_script: &str, win_ps: &str) -> PathBuf {
        let ps_path = self.dir.path().join("claude_standin.ps1");
        let ps_body = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n\
             $inText = [Console]::In.ReadToEnd()\n\
             [System.IO.File]::WriteAllText((Join-Path (Get-Location) 'prompt.txt'), $inText)\n\
             {win_ps}\n"
        );
        std::fs::write(&ps_path, ps_body).unwrap();
        let cmd_path = self.dir.path().join("claude.cmd");
        std::fs::write(
            &cmd_path,
            format!(
                "@echo off\r\npowershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{}\"\r\nexit /b %ERRORLEVEL%\r\n",
                ps_path.display()
            ),
        )
        .unwrap();
        cmd_path
    }

    fn send(&self, unix_script: &str, win_ps: &str, files: Vec<PathBuf>) {
        self.chat
            .send(AgentProvider::ClaudeCode, self.program(unix_script, win_ps), "Add a ramp", files, Some(7))
            .unwrap();
    }

    fn wait(&self) -> AgentStatus {
        let start = Instant::now();
        loop {
            let now = self.chat.run(AgentOp::Status { seen: None }).unwrap();
            if !now.busy {
                return now;
            }
            assert!(start.elapsed() < Duration::from_secs(15), "{now:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn spawn(name: &str) -> Value {
    json!({"name": name, "kind": "asset_prop", "layer": "chaos", "asset_key": "univ/TRK/AFTON/graf_0x10", "transform": {"position": [1, 0, 2]}})
}

#[test]
fn the_tools_edit_the_open_track_and_groups_are_one_step() {
    let e = editor();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(e.dir.path().join("s.sock")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "others on this computer could edit the track");
    }
    #[cfg(windows)]
    {
        let raw = std::fs::read_to_string(e.dir.path().join("s.sock")).unwrap();
        let parts: Vec<&str> = raw.split_whitespace().collect();
        assert_eq!(parts.len(), 2, "Windows socket file must contain loopback addr + 128-bit auth token");
        assert!(parts[1].len() >= 32);
    }
    let (ok, text) = e.call("spawn_entity", spawn("Ramp"));
    assert!(ok && text.contains("new_objects") && text.contains("not showing it yet"), "{text}");
    let edits: Vec<Value> = (0..5).map(|n| json!({"tool": "spawn_entity", "arguments": spawn(&format!("Bale {n}"))})).collect();
    let (ok, text) = e.call("edit_many", json!({"edits": edits}));
    assert!(ok, "{text}");
    assert_eq!((e.entities(), e.studio.lock().unwrap().undo_mark()), (6, 2));
    assert!(e.call("undo", json!({})).0);
    assert_eq!(e.entities(), 1);
}

#[test]
fn negative_bad_calls_change_nothing_and_say_why() {
    let e = editor();
    let mixed = json!({"edits": [{"tool": "spawn_entity", "arguments": spawn("Ramp")}, {"tool": "delete_entity", "arguments": {"entity_id": 99}}]});
    let (ok, text) = e.call("edit_many", mixed);
    assert!(!ok && text.contains("Nothing was changed"), "{text}");
    for (tool, arguments) in [("undo_everything", json!({})), ("spawn_entity", json!({"name": 3})), ("edit_many", json!({"edits": []}))] {
        assert!(!e.call(tool, arguments).0, "{tool}");
    }
    let undo_inside = json!({"edits": [{"tool": "undo", "arguments": {}}]});
    assert!(!e.call("edit_many", undo_inside).0);
    assert_eq!((e.entities(), e.studio.lock().unwrap().undo_mark()), (0, 0));
    assert!(mcp_reply(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, Path::new("/")).is_none());
    assert_eq!(mcp_reply("{oops", Path::new("/")).unwrap()["error"]["code"], -32700);
    let closed = mcp_reply(r#"{"id":1,"method":"tools/call","params":{"name":"undo"}}"#, &e.dir.path().join("nowhere.sock")).unwrap();
    assert!(closed["result"]["content"][0]["text"].as_str().unwrap().contains("not open"));
}

#[test]
fn the_chat_streams_words_and_undoes_one_request() {
    let e = editor();
    let given = e.dir.path().join("map.obj");
    std::fs::write(&given, "v 0 0 0").unwrap();
    e.send(
        r#"echo '{"type":"system","subtype":"init","session_id":"abc"}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"On "}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"it."}}}'
until [ -e go ]; do sleep 0.02; done
echo '{"type":"result","is_error":false,"result":"On it."}'"#,
        r#"Write-Output '{"type":"system","subtype":"init","session_id":"abc"}'
Write-Output '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"On "}}}'
Write-Output '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"it."}}}'
while (-not (Test-Path 'go')) { Start-Sleep -Milliseconds 20 }
Write-Output '{"type":"result","is_error":false,"result":"On it."}'"#,
        vec![given],
    );
    let dummy = dummy_helper_path(e.dir.path());
    assert!(e.chat.send(AgentProvider::ClaudeCode, dummy, "again", Vec::new(), None).is_err(), "two at once");
    assert!(e.call("spawn_entity", spawn("Ramp")).0);
    assert!(e.call("spawn_entity", spawn("Bale")).0);
    std::fs::write(e.dir.path().join("work/go"), "").unwrap();
    let done = e.wait();
    let items = done.items.unwrap();
    assert!(items[0].who == Who::Person && items[0].text.contains("map.obj"), "{items:?}");
    assert!(items.iter().any(|i| i.who == Who::Assistant && i.text.starts_with("On it.")), "{items:?}");
    assert_eq!((items.iter().filter(|i| i.who == Who::Action).count(), done.undoable), (2, 2));
    let prompt = std::fs::read_to_string(e.dir.path().join("work/prompt.txt")).unwrap();
    assert!(prompt.contains("Add a ramp") && prompt.contains("object 7") && prompt.contains("map.obj"), "{prompt}");
    assert!(e.dir.path().join("work/given/map.obj").is_file());
    e.chat.run(AgentOp::UndoChanges).unwrap();
    assert_eq!(e.entities(), 0);
    e.chat.run(AgentOp::Clear).unwrap();
    assert!(!e.dir.path().join("work").exists());
}

#[test]
fn negative_undo_never_takes_back_the_persons_own_edit() {
    let e = editor();
    e.send(
        "until [ -e go ]; do sleep 0.02; done",
        "while (-not (Test-Path 'go')) { Start-Sleep -Milliseconds 20 }",
        Vec::new(),
    );
    assert!(e.call("spawn_entity", spawn("Ramp")).0);
    while !e.dir.path().join("work/prompt.txt").exists() {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(e.dir.path().join("work/go"), "").unwrap();
    assert_eq!(e.wait().undoable, 1);
    let mine: StudioCommand = eod_core::command_from_tool("spawn_entity", &spawn("Mine")).unwrap();
    e.studio.lock().unwrap().dispatch(mine).unwrap();
    assert_eq!(e.wait().undoable, 0);
    assert!(e.chat.run(AgentOp::UndoChanges).is_err());
    assert_eq!(e.entities(), 2);
}

#[test]
fn stopping_ends_everything_the_assistant_started() {
    let e = editor();
    e.send(
        "sleep 300 & echo $! > child.txt; wait",
        "$p = Start-Process -FilePath 'ping.exe' -ArgumentList '-n','300','127.0.0.1' -WindowStyle Hidden -PassThru\n\
         [System.IO.File]::WriteAllText((Join-Path (Get-Location) 'child.txt'), \"$($p.Id)`n\")\n\
         Wait-Process -Id $p.Id",
        Vec::new(),
    );
    let note = e.dir.path().join("work/child.txt");
    let start = Instant::now();
    let child = loop {
        let text = std::fs::read_to_string(&note).unwrap_or_default();
        if text.ends_with('\n') {
            break text.trim().to_string();
        }
        assert!(start.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(10));
    };
    e.chat.run(AgentOp::Stop).unwrap();
    #[cfg(unix)]
    {
        let alive = std::process::Command::new("/bin/kill")
            .args(["-0", &child])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(!alive.success(), "process {child} is still running");
    }
    #[cfg(windows)]
    {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {child}"), "/NH"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!text.to_ascii_lowercase().contains("ping.exe"), "process {child} is still running: {text}");
    }
    let done = e.wait();
    assert_eq!(done.items.unwrap().last().unwrap().text, "Stopped");
}

#[test]
fn negative_a_failing_assistant_shows_its_real_reason() {
    let e = editor();
    e.send(
        r#"echo '{"type":"result","is_error":true,"result":"Not logged in · Please run /login"}'; exit 1"#,
        r#"Write-Output '{"type":"result","is_error":true,"result":"Not logged in - Please run /login"}'; exit 1"#,
        Vec::new(),
    );
    let last = e.wait().items.unwrap().pop().unwrap();
    assert!(last.who == Who::Problem && last.text.contains("not signed in"), "{last:?}");
    e.send(
        "echo 'warming up' >&2; echo 'disk is full' >&2; exit 3",
        "[Console]::Error.WriteLine('warming up'); [Console]::Error.WriteLine('disk is full'); exit 3",
        Vec::new(),
    );
    let last = e.wait().items.unwrap().pop().unwrap();
    assert_eq!(last.text, "Claude stopped: disk is full");
}
