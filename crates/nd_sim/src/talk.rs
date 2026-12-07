//! [talk] The mayor's chats with citizens ("Talk" in the person pane),
//! saved with the city so a conversation picks up where it left off.
//!
//! The lines are display only: no system reads them. A chat touches the
//! sim in two deliberate ways: a memory in the citizen
//! (`Citizen::remember`), and [r31-people] one of a short list of actions
//! the citizen's model may choose when the conversation leads there
//! ([`TalkAction`]: take a cab now, go home, sit on a bench, ...), each
//! checked by the sim and carried out through the normal trip and decision
//! code (`world/talk_actions.rs`), with the reason kept as a memory.
//! Bounded on every side: lines per person, people kept, characters per
//! line.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::CitizenId;

/// Lines kept per person (oldest dropped).
pub const LINES_PER_PERSON: usize = 16;
/// People whose chats are kept (the longest-quiet dropped).
pub const PEOPLE_KEPT: usize = 40;
/// Characters kept of one line.
pub const LINE_MAX_CHARS: usize = 500;

/// One line of a chat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TalkLine {
    pub tick: u64,
    /// The mayor said it (false: the citizen).
    pub mayor: bool,
    pub text: String,
    /// The offline stand-in wrote the citizen's line (no model).
    #[serde(default)]
    pub stand_in: bool,
    /// [r31-people] What they did because of the chat (or why they could
    /// not), in words: "Hailed a cab to Mercury Plaza.".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// Every chat, by citizen.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TalkLog {
    pub chats: BTreeMap<CitizenId, Vec<TalkLine>>,
}

impl TalkLog {
    pub fn lines(&self, id: CitizenId) -> &[TalkLine] {
        self.chats.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Add a line, keeping every cap.
    pub fn push(&mut self, id: CitizenId, line: TalkLine) {
        let mut line = line;
        line.text = clip_chars(line.text.trim(), LINE_MAX_CHARS);
        let v = self.chats.entry(id).or_default();
        v.push(line);
        if v.len() > LINES_PER_PERSON {
            let extra = v.len() - LINES_PER_PERSON;
            v.drain(..extra);
        }
        while self.chats.len() > PEOPLE_KEPT {
            let quiet = self.chats.iter().filter(|(k, _)| **k != id).min_by_key(|(_, l)| l.last().map_or(0, |x| x.tick)).map(|(k, _)| *k);
            match quiet {
                Some(k) => {
                    self.chats.remove(&k);
                }
                None => break,
            }
        }
    }

    pub fn clear(&mut self, id: CitizenId) {
        self.chats.remove(&id);
    }

    pub fn total_lines(&self) -> usize {
        self.chats.values().map(Vec::len).sum()
    }
}

// ── [r31-people] actions a chat may lead to ─────────────────────────────────

/// Something a citizen may do because of a chat with the mayor. The
/// citizen's model picks at most one a reply, from the ones offered
/// (`World::talk_offers`); the sim checks it again and carries it out
/// (`World::talk_act`). No free-form control: anything else is ignored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TalkAction {
    /// Hail a cab now (for the trip they are on, or the next one).
    Taxi,
    /// Drive (now, or the next trip).
    Drive,
    /// Walk (now, or the next trip).
    Walk,
    /// Ride the bike (now, or the next trip).
    Ride,
    /// Head home now.
    GoHome,
    /// Sit on a bench in a park near by.
    Bench,
    /// Go to a place by its name.
    GoTo(String),
    /// Call a friend (and meet up if both are free).
    CallFriend,
    /// Look for a job (or a better-paid one) now.
    LookForJob,
    /// Look for a cheaper home now.
    CheaperHome,
    /// Spend a little of the city's gift on a treat out.
    UseGift,
}

impl TalkAction {
    /// The keys a model writes after `ACTION:`.
    pub const KEYS: [&'static str; 11] = ["taxi", "drive", "walk", "ride", "go_home", "bench", "go_to", "call_friend", "look_for_job", "cheaper_home", "use_gift"];

    pub fn key(&self) -> &'static str {
        match self {
            TalkAction::Taxi => "taxi",
            TalkAction::Drive => "drive",
            TalkAction::Walk => "walk",
            TalkAction::Ride => "ride",
            TalkAction::GoHome => "go_home",
            TalkAction::Bench => "bench",
            TalkAction::GoTo(_) => "go_to",
            TalkAction::CallFriend => "call_friend",
            TalkAction::LookForJob => "look_for_job",
            TalkAction::CheaperHome => "cheaper_home",
            TalkAction::UseGift => "use_gift",
        }
    }

    /// From a key and, for `go_to`, the place's name. None for anything
    /// else (unknown keys are ignored, never guessed at).
    pub fn from_key(key: &str, arg: &str) -> Option<TalkAction> {
        Some(match key.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
            "taxi" | "cab" => TalkAction::Taxi,
            "drive" | "car" => TalkAction::Drive,
            "walk" => TalkAction::Walk,
            "ride" | "bike" => TalkAction::Ride,
            "go_home" | "home" => TalkAction::GoHome,
            "bench" | "sit" => TalkAction::Bench,
            "go_to" => {
                let a = arg.trim().trim_matches(|c| c == '"' || c == '\'');
                if a.is_empty() {
                    return None;
                }
                TalkAction::GoTo(clip_chars(a, 80))
            }
            "call_friend" => TalkAction::CallFriend,
            "look_for_job" | "job" => TalkAction::LookForJob,
            "cheaper_home" => TalkAction::CheaperHome,
            "use_gift" => TalkAction::UseGift,
            _ => return None,
        })
    }
}

/// An action offered to the citizen's model, with what it would mean now,
/// or why it cannot be done (the model may say so in character).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TalkOffer {
    pub action: TalkAction,
    /// What it would mean now, in words ("take a cab to Mercury Plaza, about $14").
    pub words: String,
    /// Why not, when it cannot be done now.
    pub why_not: Option<String>,
}

/// [r31-people] A mode a chat talked them into, for their next trip (or the
/// one they were on), until `until`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nudge {
    pub mode: crate::citizens::TripMode,
    pub until: u64,
}

/// [r31-people] What a gift is still easing: the household's money worries,
/// drawn down by the rent's shortfall each day until spent or `until_day`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GiftCushion {
    pub left: f32,
    pub given: f32,
    pub day: u64,
    pub until_day: u64,
}

/// [r31-people] The chats' and gifts' lasting effects. Saved with the city;
/// old saves load with none.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TalkEffects {
    pub nudges: BTreeMap<CitizenId, Nudge>,
    pub cushions: BTreeMap<crate::citizens::HouseholdId, GiftCushion>,
    /// Actions carried out and refused, all time (for the API).
    pub acted: u32,
    pub refused: u32,
}

/// A reply split into the spoken words and the action line, if the model
/// wrote one: a last line `ACTION: key [name] | reason`. The action line is
/// never shown as speech.
pub fn split_action(reply: &str) -> (String, Option<(TalkAction, String)>) {
    let mut words: Vec<&str> = Vec::new();
    let mut act = None;
    for line in reply.lines() {
        let t = line.trim();
        let upper = t.to_ascii_uppercase();
        let body = if upper.starts_with("ACTION:") { Some(&t[7..]) } else if upper.starts_with("[ACTION:") { Some(t[8..].trim_end_matches(']')) } else { None };
        match body {
            Some(b) => {
                if act.is_none() {
                    let (head, reason) = b.split_once('|').unwrap_or((b, ""));
                    let head = head.trim();
                    let (key, arg) = head.split_once(char::is_whitespace).unwrap_or((head, ""));
                    if !key.eq_ignore_ascii_case("none") {
                        act = TalkAction::from_key(key, arg).map(|a| (a, clip_chars(reason.trim(), 160)));
                    }
                }
            }
            None => words.push(line),
        }
    }
    (words.join("\n").trim().to_string(), act)
}

/// At most `n` characters (on a character boundary), with "..." when cut.
pub fn clip_chars(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let t: String = s.chars().take(n.saturating_sub(3)).collect();
    format!("{}...", t.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotmap::SlotMap;

    fn ids(n: usize) -> Vec<CitizenId> {
        let mut m: SlotMap<CitizenId, ()> = SlotMap::with_key();
        (0..n).map(|_| m.insert(())).collect()
    }

    fn line(tick: u64, text: &str) -> TalkLine {
        TalkLine { tick, mayor: tick % 2 == 0, text: text.into(), stand_in: false, action: None }
    }

    #[test]
    fn a_chat_keeps_its_newest_lines_only() {
        let id = ids(1)[0];
        let mut log = TalkLog::default();
        for i in 0..(LINES_PER_PERSON as u64 + 5) {
            log.push(id, line(i, &format!("line {i}")));
        }
        let l = log.lines(id);
        assert_eq!(l.len(), LINES_PER_PERSON);
        assert_eq!(l.last().unwrap().text, format!("line {}", LINES_PER_PERSON + 4));
        assert_eq!(l[0].text, "line 5", "the oldest went first");
    }

    #[test]
    fn the_longest_quiet_chat_goes_when_too_many_are_kept() {
        let people = ids(PEOPLE_KEPT + 3);
        let mut log = TalkLog::default();
        for (i, id) in people.iter().enumerate() {
            log.push(*id, line(i as u64 * 10, "hello"));
        }
        assert_eq!(log.chats.len(), PEOPLE_KEPT);
        assert!(log.lines(people[0]).is_empty() && log.lines(people[2]).is_empty(), "the quietest went");
        assert_eq!(log.lines(*people.last().unwrap()).len(), 1, "the newest stays");
        assert!(log.total_lines() <= PEOPLE_KEPT * LINES_PER_PERSON);
    }

    #[test]
    fn a_long_line_is_clipped() {
        let id = ids(1)[0];
        let mut log = TalkLog::default();
        log.push(id, line(1, &"é".repeat(LINE_MAX_CHARS * 2)));
        let t = &log.lines(id)[0].text;
        assert!(t.chars().count() <= LINE_MAX_CHARS && t.ends_with("..."));
    }

    /// [r31-people] The model's action line is split off the speech; only
    /// the known keys parse; "none" and junk are no action.
    #[test]
    fn an_action_line_is_split_off_the_reply() {
        let (w, a) = split_action("Fine, I'll grab a cab.\nACTION: taxi | the mayor's right, it's late");
        assert_eq!(w, "Fine, I'll grab a cab.");
        assert_eq!(a, Some((TalkAction::Taxi, "the mayor's right, it's late".to_string())));
        let (_, a) = split_action("Sure.\nACTION: go_to Mercury Plaza | fresh air");
        assert_eq!(a, Some((TalkAction::GoTo("Mercury Plaza".into()), "fresh air".into())));
        assert_eq!(split_action("No way.\nACTION: none").1, None);
        assert_eq!(split_action("Ha.\nACTION: launch_rocket | fun").1, None, "no free-form control");
        assert_eq!(split_action("Just words, no action.").1, None);
        assert_eq!(split_action("ACTION: go_to | nowhere").1, None, "go_to needs a place");
        for k in TalkAction::KEYS {
            let a = TalkAction::from_key(k, "Somewhere").unwrap();
            assert_eq!(a.key(), k);
        }
        let old: TalkLine = ron::from_str("(tick: 3, mayor: false, text: \"hi\")").unwrap();
        assert_eq!(old.action, None, "old lines load");
    }

    #[test]
    fn an_old_save_without_chats_loads() {
        let log: TalkLog = ron::from_str("()").unwrap();
        assert!(log.chats.is_empty());
    }
}
