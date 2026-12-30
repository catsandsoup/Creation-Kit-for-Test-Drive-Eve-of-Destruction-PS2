//! The assistant chat as the editor shows it.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    Person,
    Assistant,
    /// Something done on the track.
    Action,
    FailedAction,
    /// Why the assistant stopped.
    Problem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatItem {
    pub id: u64,
    pub who: Who,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Transcript {
    items: Vec<ChatItem>,
    next_id: u64,
    /// Goes up with every change.
    version: u64,
}

impl Transcript {
    pub fn items(&self) -> &[ChatItem] {
        &self.items
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn say(&mut self, who: Who, text: impl Into<String>) {
        self.next_id += 1;
        self.version += 1;
        self.items.push(ChatItem { id: self.next_id, who, text: text.into() });
    }

    pub fn action(&mut self, text: String, failed: bool) {
        self.say(if failed { Who::FailedAction } else { Who::Action }, text);
    }

    /// Adds to the answer being written, or begins one.
    pub fn write(&mut self, piece: &str) {
        match self.items.last_mut() {
            Some(last) if last.who == Who::Assistant => {
                last.text.push_str(piece);
                self.version += 1;
            }
            _ if piece.trim().is_empty() => {}
            _ => self.say(Who::Assistant, piece.trim_start()),
        }
    }

    /// Ends the paragraph being written, so that the next one starts apart from it.
    pub fn pause(&mut self) {
        if let Some(last) = self.items.last_mut().filter(|l| l.who == Who::Assistant) {
            last.text.truncate(last.text.trim_end().len());
            last.text.push_str("\n\n");
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.version += 1;
    }

    /// The talk so far for an assistant that does not remember it.
    pub fn retold(&self) -> String {
        const MOST: usize = 12_000;
        let lines = self.items.iter().map(|i| {
            let who = match i.who {
                Who::Person => "Person",
                Who::Assistant => "You",
                Who::Action | Who::FailedAction => "You did",
                Who::Problem => "Problem",
            };
            format!("{who}: {}\n", i.text.trim())
        });
        let all: String = lines.collect();
        let from = all.char_indices().map(|(i, _)| i).find(|i| all.len() - i <= MOST).unwrap_or(0);
        all[from..].to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streamed_words_join_up_and_actions_come_between() {
        let mut t = Transcript::default();
        t.say(Who::Person, "Add a bale");
        t.write("\n");
        t.write("Look");
        t.write("ing.");
        t.action("Placed Bale".into(), false);
        t.write("Done.");
        let seen: Vec<_> = t.items().iter().map(|i| (i.who, i.text.as_str())).collect();
        assert_eq!(seen, [
            (Who::Person, "Add a bale"), (Who::Assistant, "Looking."), (Who::Action, "Placed Bale"), (Who::Assistant, "Done."),
        ]);
        assert_eq!(t.retold(), "Person: Add a bale\nYou: Looking.\nYou did: Placed Bale\nYou: Done.\n");
    }

    #[test]
    fn a_long_talk_is_cut_at_a_whole_letter() {
        let mut t = Transcript::default();
        t.say(Who::Person, "é".repeat(20_000));
        assert!(t.retold().len() <= 12_000);
    }
}
