//! The complete list of things Claude can do on this PC. Anything that changes something
//! waits for the user to press Allow in Sali.

use crate::cleaner::{self, CATEGORIES, Category, Cleaner};
use crate::format::bytes;
use crate::monitor::Monitor;
use crate::ui::Action;
use crate::windows;
use serde_json::{Value, json};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const APPROVAL_TIME: Duration = Duration::from_secs(120);

pub const NAMES: [&str; 6] = [
    "device_status",
    "list_apps",
    "scan_caches",
    "clean_caches",
    "close_app",
    "perform",
];

pub fn definitions() -> Value {
    let none = json!({"type": "object", "properties": {}});
    let ids: Vec<_> = CATEGORIES.iter().map(|c| c.id).collect();
    let moves = Action::ALL.map(|(_, name)| name);
    json!([
        {"name": NAMES[0], "inputSchema": none,
         "description": "Current CPU, memory, disk and network use of the user's PC."},
        {"name": NAMES[1], "inputSchema": none,
         "description": "Running programs using the most memory and CPU, and whether each can be closed."},
        {"name": NAMES[2], "inputSchema": none,
         "description": "Size of each cache category that can be cleaned. Deletes nothing."},
        {"name": NAMES[3],
         "description": "Delete the files in the given cache categories. Sali asks the user to approve first.",
         "inputSchema": {"type": "object", "required": ["categories"], "properties": {
             "categories": {"type": "array", "minItems": 1, "items": {"type": "string", "enum": ids}}}}},
        {"name": NAMES[4],
         "description": "Ask a program to close its windows normally, so it can offer to save work. Sali asks the user to approve first.",
         "inputSchema": {"type": "object", "required": ["name"], "properties": {
             "name": {"type": "string", "description": "Exact program name from list_apps, such as notepad.exe"}}}},
        {"name": NAMES[5],
         "description": "Play one of your body movements on screen, when the user asks for it or it suits the moment.",
         "inputSchema": {"type": "object", "required": ["move"], "properties": {
             "move": {"type": "string", "enum": moves}}}},
    ])
}

#[derive(Clone)]
pub struct Request {
    pub id: u64,
    pub title: String,
    pub detail: String,
}

#[derive(Default)]
struct Waiting {
    /// Requests are only accepted while a chat reply is running.
    open: bool,
    next_id: u64,
    requests: Vec<(Request, Sender<bool>)>,
}

/// Questions waiting for the user's Allow or Deny.
#[derive(Clone, Default)]
pub struct Approvals(Arc<Mutex<Waiting>>);

impl Approvals {
    pub fn pending(&self) -> Option<Request> {
        self.0
            .lock()
            .unwrap()
            .requests
            .first()
            .map(|(r, _)| r.clone())
    }

    pub fn answer(&self, id: u64, allow: bool) {
        let mut waiting = self.0.lock().unwrap();
        if let Some(i) = waiting.requests.iter().position(|(r, _)| r.id == id) {
            let (_, reply) = waiting.requests.remove(i);
            let _ = reply.send(allow);
        }
    }

    pub fn open(&self) {
        self.0.lock().unwrap().open = true;
    }

    /// Deny everything still waiting, for example when the user presses Stop.
    pub fn close(&self) {
        let mut waiting = self.0.lock().unwrap();
        waiting.open = false;
        waiting.requests.clear();
    }

    fn ask(&self, title: String, detail: String, wake: &dyn Fn()) -> Result<(), String> {
        let (reply, answer) = channel();
        let id = {
            let mut waiting = self.0.lock().unwrap();
            if !waiting.open {
                return Err("The chat was stopped, so nothing was done.".into());
            }
            waiting.next_id += 1;
            let id = waiting.next_id;
            waiting
                .requests
                .push((Request { id, title, detail }, reply));
            id
        };
        wake();
        let result = answer.recv_timeout(APPROVAL_TIME);
        self.0.lock().unwrap().requests.retain(|(r, _)| r.id != id);
        wake();
        match result {
            Ok(true) => Ok(()),
            Ok(false) => Err("The user did not allow this. Nothing was done.".into()),
            Err(_) => Err("The user did not answer. Nothing was done.".into()),
        }
    }
}

#[derive(Clone)]
pub struct Tools {
    pub monitor: Monitor,
    pub approvals: Approvals,
    /// The next move for the avatar to play.
    pub act: Arc<Mutex<Option<Action>>>,
    /// Redraws the window when a question appears.
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

impl Tools {
    pub fn call(&self, name: &str, args: &Value) -> Result<String, String> {
        match name {
            "device_status" => self.device_status(),
            "list_apps" => Ok(self.list_apps()),
            "scan_caches" => self.scan_caches(),
            "clean_caches" => self.clean_caches(args),
            "close_app" => self.close_app(args),
            "perform" => {
                let action = args["move"]
                    .as_str()
                    .and_then(Action::named)
                    .ok_or("Unknown move.")?;
                *self.act.lock().unwrap() = Some(action);
                (self.wake)();
                Ok("Done.".into())
            }
            _ => Err(format!("Unknown tool: {name}")),
        }
    }

    fn device_status(&self) -> Result<String, String> {
        let s = self.monitor.snapshot();
        if !s.ready {
            return Err("Still taking the first reading. Try again in two seconds.".into());
        }
        let disks: Vec<_> = s
            .disks
            .iter()
            .map(|d| json!({"disk": d.name, "used": bytes(d.used), "total": bytes(d.total)}))
            .collect();
        Ok(json!({
            "cpu_percent": s.cpu.round(),
            "memory_percent": s.memory_percent().round(),
            "memory_used": bytes(s.memory_used),
            "memory_total": bytes(s.memory_total),
            "disks": disks,
            "download_per_second": bytes(s.download),
            "upload_per_second": bytes(s.upload),
        })
        .to_string())
    }

    fn list_apps(&self) -> String {
        let closable = windows::closable_apps();
        let apps: Vec<_> = self
            .monitor
            .snapshot()
            .apps
            .into_iter()
            .enumerate()
            .filter(|(i, a)| *i < 15 || closable.contains(&a.name.to_lowercase()))
            .map(|(_, a)| {
                json!({
                    "can_close": closable.contains(&a.name.to_lowercase()),
                    "name": a.name,
                    "memory": bytes(a.memory),
                    "cpu_percent": (a.cpu * 10.0).round() / 10.0,
                })
            })
            .collect();
        json!(apps).to_string()
    }

    /// The program that has to be closed before this category can be cleaned, if it is running.
    pub fn blocked_by(&self, category: &Category) -> Option<&'static str> {
        let program = category.program?;
        let running = self.monitor.snapshot().apps;
        running
            .iter()
            .any(|a| a.name.eq_ignore_ascii_case(program))
            .then_some(program)
    }

    fn scan_caches(&self) -> Result<String, String> {
        let cleaner = Cleaner::for_user().ok_or("The app data folder was not found.")?;
        let found: Vec<_> = CATEGORIES
            .iter()
            .map(|c| {
                let tally = cleaner.scan(c);
                json!({"category": c.id, "name": c.name, "size": bytes(tally.bytes),
                       "files": tally.files, "close_first": self.blocked_by(c)})
            })
            .collect();
        Ok(json!(found).to_string())
    }

    fn clean_caches(&self, args: &Value) -> Result<String, String> {
        let chosen = parse_categories(args)?;
        for c in &chosen {
            if let Some(program) = self.blocked_by(c) {
                return Err(format!(
                    "{program} must be closed before cleaning {}.",
                    c.name
                ));
            }
        }
        let cleaner = Cleaner::for_user().ok_or("The app data folder was not found.")?;
        let lines: Vec<_> = chosen
            .iter()
            .map(|c| format!("{}: {}", c.name, bytes(cleaner.scan(c).bytes)))
            .collect();
        let detail = format!("{}\n\nDeleted files can't be restored.", lines.join("\n"));
        self.approvals
            .ask("Delete these cache files?".into(), detail, &*self.wake)?;

        let mut done = Vec::new();
        for c in chosen {
            // The browser may have been opened while the question was on screen.
            if let Some(program) = self.blocked_by(c) {
                done.push(format!("{}: skipped, {program} is running", c.name));
                continue;
            }
            let t = cleaner.clean(c);
            done.push(format!(
                "{}: freed {}, {} files in use",
                c.name,
                bytes(t.bytes),
                t.skipped
            ));
        }
        Ok(done.join("\n"))
    }

    fn close_app(&self, args: &Value) -> Result<String, String> {
        let name = args["name"]
            .as_str()
            .ok_or("A program name is needed.")?
            .to_lowercase();
        if !windows::closable_apps().contains(&name) {
            return Err(format!("{name} has no open window that Sali can close."));
        }
        self.approvals.ask(
            format!("Close {name}?"),
            "All its windows will be asked to close. It can still ask you to save your work."
                .into(),
            &*self.wake,
        )?;
        windows::close_app(&name)
    }
}

fn parse_categories(args: &Value) -> Result<Vec<&'static Category>, String> {
    let ids = args["categories"]
        .as_array()
        .ok_or("A list of categories is needed.")?;
    let mut chosen: Vec<&'static Category> = Vec::new();
    for id in ids {
        let id = id.as_str().unwrap_or_default();
        let c = cleaner::category(id).ok_or(format!("Unknown category: {id}"))?;
        if !chosen.iter().any(|x| x.id == c.id) {
            chosen.push(c);
        }
    }
    if chosen.is_empty() {
        return Err("A list of categories is needed.".into());
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_categories_are_accepted() {
        let ok = parse_categories(&json!({"categories": ["temp", "temp", "edge"]})).unwrap();
        assert_eq!(ok.len(), 2);
        for bad in [
            json!({}),
            json!({"categories": []}),
            json!({"categories": ["C:\\"]}),
        ] {
            assert!(parse_categories(&bad).is_err());
        }
    }

    #[test]
    fn approvals_follow_the_users_answer() {
        for allow in [true, false] {
            let approvals = Approvals::default();
            approvals.open();
            let user = approvals.clone();
            let wake = move || {
                if let Some(r) = user.pending() {
                    user.answer(r.id, allow);
                }
            };
            assert_eq!(approvals.ask("t".into(), "d".into(), &wake).is_ok(), allow);
            assert!(approvals.pending().is_none());
        }
    }

    #[test]
    fn stopping_the_chat_denies_everything() {
        let approvals = Approvals::default();
        assert!(approvals.ask("t".into(), "d".into(), &|| ()).is_err());
        approvals.open();
        let user = approvals.clone();
        assert!(
            approvals
                .ask("t".into(), "d".into(), &move || user.close())
                .is_err()
        );
    }
}
