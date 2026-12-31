//! The assistant chat of the editor: one request at a time, with the person's own `claude` or
//! `codex` doing the work through the editor's tools (`PLAT-AGENT-01`).

use crate::agent_desk::AgentDesk;
use crate::agent_hook::{find_program, AgentProvider};
use crate::agent_register::{connect, is_connected, settings_file};
use crate::agent_run::{end, listen, Event, Request};
use crate::agent_socket::{studio_socket, StudioAgentSocketServer};
use crate::agent_tools::GUIDE;
use crate::transcript::{ChatItem, Transcript, Who};
use eod_formats::default_kit_cache_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AgentOp {
    /// Lets assistants reach the open track.
    Listen,
    /// `seen` is the version of the chat the caller already has.
    Status {
        #[serde(default)]
        seen: Option<u64>,
    },
    Send {
        provider: AgentProvider,
        text: String,
        #[serde(default)]
        files: Vec<PathBuf>,
        #[serde(default)]
        selected: Option<u64>,
    },
    Stop,
    /// Takes back everything the last request changed.
    UndoChanges,
    /// Forgets the talk and the files that were given to it.
    Clear,
    /// Adds the editor's tools to an assistant app's own settings.
    Connect { provider: AgentProvider },
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderStatus {
    pub provider: AgentProvider,
    pub name: &'static str,
    /// The program is on this computer.
    pub found: bool,
    pub chats_here: bool,
    /// The app's own settings already have the editor's tools.
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentStatus {
    pub busy: bool,
    pub version: u64,
    /// Left out when nothing changed since `seen`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<ChatItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub providers: Option<Vec<ProviderStatus>>,
    /// Steps that "Undo these changes" takes back.
    pub undoable: u64,
    /// Changes with every edit of the track, whoever makes it.
    pub scene_revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// One running request.
struct Run {
    group: Arc<AtomicU32>,
    stopped: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

pub struct AgentChat {
    desk: Arc<AgentDesk>,
    door: Mutex<Option<StudioAgentSocketServer>>,
    run: Mutex<Option<Run>>,
    /// Claude's name for the talk, so a follow-up continues it.
    session: Arc<Mutex<Option<String>>>,
    last: Mutex<Option<AgentProvider>>,
    home: PathBuf,
    folder: PathBuf,
    socket: PathBuf,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The bundled `eod-kit-mcp`, beside the running program.
fn helper() -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "eod-kit-mcp.exe" } else { "eod-kit-mcp" };
    let beside = || std::env::current_exe().ok().map(|exe| exe.with_file_name(name));
    let found = std::env::var_os("EOD_KIT_MCP").map(PathBuf::from).or_else(beside).filter(|p| p.is_file());
    found.ok_or_else(|| format!("Part of the app is missing ({name}). Install EOD Creation Kit again."))
}

impl AgentChat {
    pub fn new(desk: AgentDesk) -> Self {
        let home = std::env::var_os("EOD_ASSISTANT_HOME")
            .or_else(|| std::env::var_os("HOME"))
            .or_else(|| std::env::var_os("USERPROFILE"));
        let folder = default_kit_cache_dir().with_file_name("assistant");
        Self::at(desk, home.map(PathBuf::from).unwrap_or_default(), folder, studio_socket())
    }

    /// With its files, settings and door in chosen places.
    pub fn at(desk: AgentDesk, home: PathBuf, folder: PathBuf, socket: PathBuf) -> Self {
        Self {
            desk: Arc::new(desk),
            door: Mutex::new(None),
            run: Mutex::new(None),
            session: Arc::default(),
            last: Mutex::new(None),
            home,
            folder,
            socket,
        }
    }

    pub fn desk(&self) -> &AgentDesk {
        &self.desk
    }

    pub fn run(&self, op: AgentOp) -> Result<AgentStatus, String> {
        let mut seen = None;
        let mut message = None;
        match op {
            AgentOp::Listen => drop(self.open_door()?),
            AgentOp::Status { seen: s } => seen = s,
            AgentOp::Send { provider, text, files, selected } => {
                let program = find_program(provider).filter(|_| provider.chats_here());
                let program = program.ok_or_else(|| format!("{} is not on this computer", provider.display_name()))?;
                self.send(provider, program, &text, files, selected)?;
            }
            AgentOp::Stop => self.stop(),
            AgentOp::UndoChanges => {
                let steps = self.desk.undo_turn()?;
                let what = if steps == 1 { "the change".to_string() } else { format!("{steps} changes") };
                self.talk().action(format!("You took back {what}"), false);
            }
            AgentOp::Clear => {
                self.stop();
                self.talk().clear();
                *lock(&self.session) = None;
                // Only copies are in there.
                let _ = fs::remove_dir_all(&self.folder);
            }
            AgentOp::Connect { provider } => {
                let copy = connect(provider, &self.home, &helper()?)?;
                let name = provider.display_name();
                let kept = copy.map(|c| format!(" Your old settings are kept in {}.", c.display())).unwrap_or_default();
                message = Some(format!("{name} can now edit the open track. Restart it to see the tools.{kept}"));
            }
        }
        Ok(self.status(seen, message))
    }

    fn talk(&self) -> MutexGuard<'_, Transcript> {
        lock(&self.desk.transcript)
    }

    fn busy(&self) -> bool {
        lock(&self.run).as_ref().is_some_and(|r| !r.thread.is_finished())
    }

    fn status(&self, seen: Option<u64>, message: Option<String>) -> AgentStatus {
        let busy = self.busy();
        let undoable = if busy { 0 } else { self.desk.undoable_steps() };
        let scene_revision = self.desk.studio().map(|s| s.scene_revision()).unwrap_or(0);
        let providers = seen.is_none().then(|| {
            let helper = helper().ok();
            let row = |provider: AgentProvider| ProviderStatus {
                provider,
                name: provider.display_name(),
                found: find_program(provider).is_some() || settings_file(provider, &self.home).is_file(),
                chats_here: provider.chats_here() && find_program(provider).is_some(),
                connected: helper.as_ref().is_some_and(|h| is_connected(provider, &self.home, h)),
            };
            AgentProvider::ALL.map(row).to_vec()
        });
        let talk = self.talk();
        let items = (seen != Some(talk.version())).then(|| talk.items().to_vec());
        AgentStatus { busy, version: talk.version(), items, providers, undoable, scene_revision, message }
    }

    /// The path assistants connect to.
    fn open_door(&self) -> Result<PathBuf, String> {
        let mut door = lock(&self.door);
        if door.is_none() {
            let new = StudioAgentSocketServer::start(self.socket.clone(), Arc::clone(&self.desk));
            *door = Some(new.map_err(|e| format!("Assistants cannot reach the editor: {e}"))?);
        }
        Ok(door.as_ref().map(|d| d.path().to_path_buf()).unwrap_or_default())
    }

    /// Hands one request to the program. The answer arrives in the chat.
    pub fn send(&self, provider: AgentProvider, program: PathBuf, text: &str, files: Vec<PathBuf>, selected: Option<u64>) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Write what you want first".into());
        }
        let mut run = lock(&self.run);
        if run.as_ref().is_some_and(|r| !r.thread.is_finished()) {
            return Err("The assistant is still working. Stop it first, or wait.".into());
        }
        let (socket, helper) = (self.open_door()?, helper()?);
        self.desk.begin_turn()?;
        let changed_hands = lock(&self.last).replace(provider).is_some_and(|before| before != provider);
        let session = lock(&self.session).clone().filter(|_| provider == AgentProvider::ClaudeCode && !changed_hands);
        let mut prompt = String::new();
        if provider == AgentProvider::Codex {
            prompt += &format!("{GUIDE}\n\n");
        }
        if session.is_none() && !self.talk().items().is_empty() {
            prompt += &format!("What was said and done before:\n{}\n", self.talk().retold());
        }
        if let Some(id) = selected {
            prompt += &format!("The person has object {id} selected.\n");
        }
        let names: Vec<String> = files.iter().filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
        if let Some(twice) = names.iter().enumerate().find(|(n, name)| names[..*n].contains(name)) {
            return Err(format!("Two of the files are called {}. Give one of them another name.", twice.1));
        }
        if !names.is_empty() {
            prompt += &format!("The person gave you files. They are in the folder `given`: {}\n", names.join(", "));
        }
        prompt += &format!("The person writes:\n{text}");
        let shown = if names.is_empty() { text.to_string() } else { format!("{text}\n📎 {}", names.join(", ")) };
        self.talk().say(Who::Person, shown);

        let request = Request { provider, program, helper, socket, folder: self.folder.clone(), prompt, session };
        let (group, stopped) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (mine, halt) = (Arc::clone(&group), Arc::clone(&stopped));
        let (talk, session) = (Arc::clone(&self.desk.transcript), Arc::clone(&self.session));
        let thread = std::thread::spawn(move || {
            let result = answer(&request, &files, &mine, &halt, &talk, &session);
            let mut talk = lock(&talk);
            if halt.load(Ordering::SeqCst) {
                talk.say(Who::Problem, "Stopped");
            } else if let Err(why) = result {
                // A talk that broke off cannot be continued by name.
                *lock(&session) = None;
                talk.say(Who::Problem, why);
            }
        });
        *run = Some(Run { group, stopped, thread });
        Ok(())
    }

    fn stop(&self) {
        let Some(run) = lock(&self.run).take() else { return };
        if run.thread.is_finished() {
            return;
        }
        run.stopped.store(true, Ordering::SeqCst);
        let group = run.group.load(Ordering::SeqCst);
        if group != 0 {
            end(group);
        }
        let _ = run.thread.join();
    }
}

impl Drop for AgentChat {
    fn drop(&mut self) {
        self.stop();
    }
}

fn answer(
    request: &Request,
    files: &[PathBuf],
    group: &AtomicU32,
    halt: &AtomicBool,
    talk: &Mutex<Transcript>,
    session: &Mutex<Option<String>>,
) -> Result<(), String> {
    let given = request.folder.join("given");
    fs::create_dir_all(&given).map_err(|e| format!("The assistant's folder could not be made: {e}"))?;
    for file in files {
        let name = file.file_name().ok_or("That cannot be given to the assistant")?;
        copy_in(file, &given.join(name), halt).map_err(|e| format!("{} could not be read: {e}", name.to_string_lossy()))?;
    }
    let mut child = request.start()?;
    group.store(child.id(), Ordering::SeqCst);
    // Stop may have been pressed before there was anything to stop.
    if halt.load(Ordering::SeqCst) {
        end(child.id());
    }
    let result = listen(request.provider, &mut child, |event| match event {
        Event::Session(id) => *lock(session) = Some(id),
        Event::Words(words) => lock(talk).write(&words),
        Event::Paragraph => lock(talk).pause(),
        Event::Failed(_) => {}
    });
    // The program is gone, and its number may soon belong to another.
    group.store(0, Ordering::SeqCst);
    result
}

/// Copies a file or folder. Links are left out, since they may lead anywhere.
fn copy_in(from: &Path, to: &Path, halt: &AtomicBool) -> std::io::Result<()> {
    if halt.load(Ordering::SeqCst) {
        return Ok(());
    }
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_in(&entry.path(), &to.join(entry.file_name()), halt)?;
        }
    } else if kind.is_file() {
        fs::copy(from, to)?;
    }
    Ok(())
}
