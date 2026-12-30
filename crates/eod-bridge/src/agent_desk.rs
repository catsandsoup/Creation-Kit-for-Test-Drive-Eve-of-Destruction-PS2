//! Where AI assistants work on the open track: every call goes through the same commands, the same
//! Undo and the same running game as the person's own edits (`PLAT-AGENT-01`).

use crate::agent_tools::{describe, read_tool};
use crate::live_ground::with_ground;
use crate::live_sync::DeltaSyncReport;
use crate::supervisor::EodSupervisor;
use crate::transcript::Transcript;
use crate::world_query::{entity_bounds, GameLink};
use eod_core::{command_from_tool, stand, StudioCommand, StudioState};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const MOST_EDITS_AT_ONCE: usize = 500;
/// How long a call waits for the person to finish a drag or a brush stroke.
const PATIENCE: Duration = Duration::from_secs(10);
/// These work on the whole track or the history, so they cannot be part of a group.
const ALONE: &[&str] = &["undo", "redo", "add_track", "save_project", "save_all", "save_current_mode", "export_eod_mod_package", "edit_many"];

/// What a tool says back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolAnswer {
    pub text: String,
    pub png: Option<Vec<u8>>,
    pub failed: bool,
}

impl ToolAnswer {
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub(crate) fn json(value: &Value) -> Self {
        Self::text(value.to_string())
    }
}

/// The edits of one request in the chat, by Undo step.
#[derive(Debug, Clone, Copy)]
struct Turn {
    start: u64,
    /// After the assistant's last edit.
    now: u64,
    /// The person edited in between, so the steps are not only the assistant's.
    mixed: bool,
}

pub struct AgentDesk {
    pub(crate) studio: Arc<Mutex<StudioState>>,
    pub(crate) supervisor: Arc<Mutex<EodSupervisor>>,
    pub(crate) link: GameLink,
    pub(crate) pictures: PathBuf,
    pub(crate) transcript: Arc<Mutex<Transcript>>,
    turn: Mutex<Option<Turn>>,
    /// One call at a time, whoever sends it.
    working: Mutex<()>,
}

impl AgentDesk {
    pub fn new(studio: Arc<Mutex<StudioState>>, supervisor: Arc<Mutex<EodSupervisor>>) -> Self {
        let (link, pictures) = {
            let sup = supervisor.lock().unwrap_or_else(|e| e.into_inner());
            (sup.game_link(), sup.frame_stream_path().to_path_buf())
        };
        Self { studio, supervisor, link, pictures, transcript: Arc::default(), turn: Mutex::new(None), working: Mutex::new(()) }
    }

    pub(crate) fn studio(&self) -> Result<MutexGuard<'_, StudioState>, String> {
        self.studio.lock().map_err(|_| "studio lock poisoned".to_string())
    }

    /// Runs one tool and writes it into the chat.
    pub fn call(&self, name: &str, arguments: &Value) -> ToolAnswer {
        let _one = self.working.lock().unwrap_or_else(|e| e.into_inner());
        let answer = match read_tool(self, name, arguments) {
            Some(answer) => answer,
            None => self.edit(name, arguments),
        };
        let answer = answer.unwrap_or_else(|why| ToolAnswer { text: why, png: None, failed: true });
        if let Ok(mut t) = self.transcript.lock() {
            t.action(describe(name, arguments, &answer), answer.failed);
        }
        answer
    }

    fn edit(&self, name: &str, arguments: &Value) -> Result<ToolAnswer, String> {
        if self.supervisor.lock().map_err(|_| "supervisor lock poisoned")?.is_guest() {
            return Err("This track belongs to the host of the lobby. Only the host can edit it.".into());
        }
        if name != "edit_many" {
            return self.apply(vec![command_from_tool(name, arguments)?], false);
        }
        let edits = arguments["edits"].as_array().filter(|e| !e.is_empty()).ok_or("edits must be a list of edits")?;
        if edits.len() > MOST_EDITS_AT_ONCE {
            return Err(format!("{} edits are too many; send at most {MOST_EDITS_AT_ONCE} at once", edits.len()));
        }
        let mut commands = Vec::with_capacity(edits.len());
        for (n, edit) in edits.iter().enumerate() {
            let tool = edit["tool"].as_str().unwrap_or_default();
            if ALONE.contains(&tool) {
                return Err(format!("edit {n}: {tool} cannot be part of a group"));
            }
            commands.push(command_from_tool(tool, &edit["arguments"]).map_err(|e| format!("edit {n}: {e}"))?);
        }
        self.apply(commands, true)
    }

    /// Makes the changes as one step to undo, and shows them in the running game.
    fn apply(&self, commands: Vec<StudioCommand>, group: bool) -> Result<ToolAnswer, String> {
        let commands: Vec<_> = commands
            .into_iter()
            .map(|c| with_ground(c, &self.studio, &self.link).map_err(|e| format!("This needs the running game to measure the ground: {e}")))
            .collect::<Result<_, _>>()?;
        let mut messages = Vec::new();
        let made = {
            let mut studio = self.studio_at_rest()?;
            let commands: Vec<_> = commands.into_iter().map(|c| from_base(c, &studio)).collect();
            let before = studio.undo_mark();
            let had: HashSet<u64> = studio.scene().map(|s| s.entities.iter().map(|e| e.id).collect()).unwrap_or_default();
            let lines = studio.path_list().len();
            if group {
                studio.dispatch(StudioCommand::BeginGesture).map_err(|e| e.to_string())?;
            }
            for (n, command) in commands.into_iter().enumerate() {
                match studio.dispatch(command) {
                    Ok(done) => messages.push(done.message),
                    Err(e) if group => {
                        studio.dispatch(StudioCommand::EndGesture { cancel: true }).map_err(|e| e.to_string())?;
                        return Err(format!("Nothing was changed, because edit {n} did not work: {e}"));
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
            if group {
                studio.dispatch(StudioCommand::EndGesture { cancel: false }).map_err(|e| e.to_string())?;
            }
            self.count_steps(before, studio.undo_mark());
            let new: Vec<u64> = studio.scene().map(|s| s.entities.iter().map(|e| e.id).filter(|id| !had.contains(id)).collect()).unwrap_or_default();
            let paths = studio.path_list();
            let lines = json!(paths.iter().skip(lines).map(|p| p.path).collect::<Vec<_>>());
            (new, lines)
        };
        let shown = self.show();
        messages.dedup();
        messages.truncate(12);
        let mut answer = json!({"done": messages});
        if !made.0.is_empty() {
            answer["new_objects"] = json!(made.0);
        }
        if let Ok((min, max)) = made.0.first().filter(|_| made.0.len() == 1).map_or(Err(String::new()), |id| entity_bounds(&self.link, *id)) {
            answer["occupies"] = json!({"min": min, "max": max});
        }
        if made.1.as_array().is_some_and(|l| !l.is_empty()) {
            answer["new_lines"] = made.1;
        }
        match shown {
            Ok(report) if report.failed_count > 0 => {
                answer["problem"] = json!(format!("The project has the change, but the running game refused part of it: {}", report.problems.join("; ")));
                Ok(ToolAnswer { failed: true, ..ToolAnswer::json(&answer) })
            }
            Ok(_) => Ok(ToolAnswer::json(&answer)),
            Err(why) => {
                answer["note"] = json!(format!("The change is in the project. The game is not showing it yet: {why}"));
                Ok(ToolAnswer::json(&answer))
            }
        }
    }

    /// The track, once the person's own drag or stroke has ended.
    fn studio_at_rest(&self) -> Result<MutexGuard<'_, StudioState>, String> {
        let start = Instant::now();
        loop {
            let studio = self.studio()?;
            if !studio.gesture_is_open() {
                return Ok(studio);
            }
            drop(studio);
            if start.elapsed() > PATIENCE {
                return Err("The person is dragging something in the editor right now. Try again in a moment.".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Sends waiting edits to the game, or the whole track if it missed something.
    fn show(&self) -> Result<DeltaSyncReport, String> {
        let (bundle, deltas) = {
            let mut studio = self.studio()?;
            (studio.bundle_dir().map(|b| b.to_path_buf()), studio.take_pending_deltas())
        };
        let sup = self.supervisor.lock().map_err(|_| "supervisor lock poisoned")?;
        sup.flush_deltas(bundle.as_deref(), &deltas).or_else(|_| sup.sync_whole_scene(&self.studio))
    }

    fn count_steps(&self, before: u64, after: u64) {
        if let Some(turn) = self.turn.lock().ok().as_deref_mut().and_then(Option::as_mut) {
            turn.mixed |= before != turn.now;
            turn.now = after;
        }
    }

    /// Everything from here on belongs to a new request.
    pub(crate) fn begin_turn(&self) -> Result<(), String> {
        let mark = self.studio()?.undo_mark();
        *self.turn.lock().map_err(|_| "turn lock poisoned")? = Some(Turn { start: mark, now: mark, mixed: false });
        Ok(())
    }

    /// How many steps "Undo these changes" would take back. 0 when it cannot.
    pub(crate) fn undoable_steps(&self) -> u64 {
        let Ok(Some(turn)) = self.turn.lock().map(|t| *t) else { return 0 };
        let unchanged = self.studio().is_ok_and(|s| s.undo_mark() == turn.now);
        if turn.mixed || !unchanged { 0 } else { turn.now.saturating_sub(turn.start) }
    }

    /// Takes back everything the last request changed.
    pub(crate) fn undo_turn(&self) -> Result<u64, String> {
        let _one = self.working.lock().unwrap_or_else(|e| e.into_inner());
        let steps = self.undoable_steps();
        if steps == 0 {
            return Err("You changed the track after the assistant did. Use Undo to go back step by step.".into());
        }
        {
            let mut studio = self.studio_at_rest()?;
            for _ in 0..steps {
                studio.dispatch(StudioCommand::Undo).map_err(|e| e.to_string())?;
            }
        }
        *self.turn.lock().map_err(|_| "turn lock poisoned")? = None;
        // Without a running game there is nothing to show.
        let _ = self.show();
        Ok(steps)
    }
}

/// Assistants give the middle of an object's base, whatever its origin is.
fn from_base(mut command: StudioCommand, studio: &StudioState) -> StudioCommand {
    match &mut command {
        StudioCommand::SpawnEntity { asset_key, transform, .. } => *transform = stand(*transform, asset_key.as_deref()),
        StudioCommand::SetEntityTransform { entity_id, transform } => {
            let entity = studio.scene().and_then(|s| s.entities.iter().find(|e| e.id == *entity_id));
            *transform = stand(*transform, entity.and_then(|e| e.asset_key.as_deref()));
        }
        StudioCommand::BatchSpawnEntities { items, .. } => {
            for i in items {
                i.transform = stand(i.transform, i.asset_key.as_deref());
            }
        }
        _ => {}
    }
    command
}
