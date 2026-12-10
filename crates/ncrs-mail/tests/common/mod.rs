#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a failing assertion is the signal"
)]

//! A fake IMAP server that keeps folders and answers what the sync asks. It accepts any number of
//! connections; the folders can be changed between two runs.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone)]
pub struct FakeMail {
    pub uid: u32,
    pub raw: Vec<u8>,
    pub flags: String,
    /// Gmail: what `X-GM-LABELS` lists, as the server sends it (`\Inbox`, `Rechnungen`).
    pub labels: Vec<String>,
}

#[derive(Clone)]
pub struct FakeFolder {
    pub validity: u32,
    pub mails: Vec<FakeMail>,
}

#[derive(Default)]
struct State {
    folders: BTreeMap<String, FakeFolder>,
    log: Vec<String>,
    silent_on_body_fetch: bool,
    silent_on_examine: bool,
    /// What `UID SEARCH` answers instead of every uid of the folder.
    search_result: Option<Vec<u32>>,
    /// What `LIST` shows: the attributes and the name of every folder.
    listed: Vec<(String, String)>,
    /// Once the mail of `deliver_on_next_idle` has come, `EXAMINE` leaves out `UIDVALIDITY`.
    omit_validity_after_delivery: bool,
    /// Whether that mail has come.
    delivered: bool,
    /// Put into `INBOX` when an `IDLE` begins, announced as the new mail.
    arrives_on_idle: Option<FakeMail>,
}

pub struct FakeImap {
    address: SocketAddr,
    state: Arc<Mutex<State>>,
}

impl FakeImap {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(serve(stream, Arc::clone(&shared)));
            }
        });
        Self { address, state }
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn set_folder(&self, name: &str, folder: FakeFolder) {
        self.state
            .lock()
            .unwrap()
            .folders
            .insert(name.to_owned(), folder);
    }

    /// While on, a `UID FETCH` for bodies is read and never answered; the connection stays open.
    pub fn go_silent_on_body_fetch(&self, silent: bool) {
        self.state.lock().unwrap().silent_on_body_fetch = silent;
    }

    /// While on, `EXAMINE` and `SELECT` are read and never answered.
    pub fn go_silent_on_examine(&self, silent: bool) {
        self.state.lock().unwrap().silent_on_examine = silent;
    }

    /// `UID SEARCH` answers these uids whatever its criteria say.
    pub fn answer_search_with(&self, uids: Vec<u32>) {
        self.state.lock().unwrap().search_result = Some(uids);
    }

    /// `LIST` shows these folders; `attributes` is the text inside the parentheses.
    pub fn set_listed(&self, folders: &[(&str, &str)]) {
        self.state.lock().unwrap().listed = folders
            .iter()
            .map(|(attributes, name)| ((*attributes).to_owned(), (*name).to_owned()))
            .collect();
    }

    /// After the delivery of `deliver_on_next_idle`, `EXAMINE` says no `UIDVALIDITY`: it still
    /// shows the new `UIDNEXT`, but a run over the folder fails.
    pub fn omit_validity_after_delivery(&self) {
        self.state.lock().unwrap().omit_validity_after_delivery = true;
    }

    /// The next `IDLE` finds this mail new in `INBOX` and announces it.
    pub fn deliver_on_next_idle(&self, mail: FakeMail) {
        self.state.lock().unwrap().arrives_on_idle = Some(mail);
    }

    /// The commands the server got since the last call.
    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.state.lock().unwrap().log)
    }
}

pub fn fake_mail(uid: u32, raw: &[u8]) -> FakeMail {
    FakeMail {
        uid,
        raw: raw.to_vec(),
        flags: "\\Seen".to_owned(),
        labels: Vec::new(),
    }
}

async fn serve(stream: TcpStream, state: Arc<Mutex<State>>) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read);
    if write.write_all(b"* OK IMAP ready\r\n").await.is_err() {
        return;
    }
    let mut selected = String::new();
    loop {
        let mut raw_line = String::new();
        match lines.read_line(&mut raw_line).await {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let line = raw_line.trim_end_matches(['\r', '\n']).to_owned();
        let (tag, command) = line.split_once(' ').unwrap();
        if command == "IDLE" {
            let announced = start_idle(&mut state.lock().unwrap());
            if write
                .write_all(format!("+ idling\r\n{announced}").as_bytes())
                .await
                .is_err()
                || !wait_for_done(&mut lines).await
                || write
                    .write_all(format!("{tag} OK IDLE terminated\r\n").as_bytes())
                    .await
                    .is_err()
            {
                return;
            }
            continue;
        }
        let answer = {
            let mut guard = state.lock().unwrap();
            guard.log.push(command.to_owned());
            if guard.silent_on_body_fetch
                && command.starts_with("UID FETCH ")
                && command.contains("BODY")
            {
                continue;
            }
            if guard.silent_on_examine
                && (command.starts_with("EXAMINE ") || command.starts_with("SELECT "))
            {
                continue;
            }
            answer_to(&guard, &mut selected, tag, command)
        };
        if write.write_all(&answer).await.is_err() || command.starts_with("LOGOUT") {
            return;
        }
    }
}

/// Delivers the mail waiting for an `IDLE`; what is announced is the line to send after `+`.
fn start_idle(state: &mut State) -> String {
    state.log.push("IDLE".to_owned());
    let Some(mail) = state.arrives_on_idle.take() else {
        return String::new();
    };
    state.delivered = true;
    let inbox = state.folders.get_mut("INBOX").unwrap();
    inbox.mails.push(mail);
    format!("* {} EXISTS\r\n", inbox.mails.len())
}

/// Reads until the client ends the `IDLE`; `false` when the connection is gone.
async fn wait_for_done(lines: &mut BufReader<tokio::net::tcp::OwnedReadHalf>) -> bool {
    loop {
        let mut line = String::new();
        match lines.read_line(&mut line).await {
            Ok(0) | Err(_) => return false,
            Ok(_) if line.trim().eq_ignore_ascii_case("DONE") => return true,
            Ok(_) => {}
        }
    }
}

fn answer_to(state: &State, selected: &mut String, tag: &str, command: &str) -> Vec<u8> {
    let folders = &state.folders;
    if command.starts_with("LOGIN") {
        return format!("{tag} OK LOGIN completed\r\n").into_bytes();
    }
    if command.starts_with("CAPABILITY") {
        return format!("* CAPABILITY IMAP4rev1 UIDPLUS IDLE\r\n{tag} OK done\r\n").into_bytes();
    }
    if command.starts_with("LOGOUT") {
        return format!("* BYE bye\r\n{tag} OK LOGOUT completed\r\n").into_bytes();
    }
    if command.starts_with("LIST ") {
        let mut answer = String::new();
        for (attributes, name) in &state.listed {
            answer.push_str(&format!("* LIST ({attributes}) \"/\" \"{name}\"\r\n"));
        }
        answer.push_str(&format!("{tag} OK LIST completed\r\n"));
        return answer.into_bytes();
    }
    if let Some(name) = command
        .strip_prefix("EXAMINE ")
        .or_else(|| command.strip_prefix("SELECT "))
    {
        *selected = name.trim_matches('"').to_owned();
        let Some(folder) = folders.get(selected.as_str()) else {
            return format!("{tag} NO no such folder\r\n").into_bytes();
        };
        let validity = if state.omit_validity_after_delivery && state.delivered {
            String::new()
        } else {
            format!("* OK [UIDVALIDITY {}] valid\r\n", folder.validity)
        };
        return format!(
            "* {} EXISTS\r\n* 0 RECENT\r\n* FLAGS (\\Seen \\Answered \\Flagged \\Draft)\r\n\
             {validity}* OK [UIDNEXT {}] next\r\n\
             {tag} OK [READ-ONLY] done\r\n",
            folder.mails.len(),
            folder.mails.iter().map(|mail| mail.uid).max().unwrap_or(0) + 1,
        )
        .into_bytes();
    }
    let Some(folder) = folders.get(selected.as_str()) else {
        return format!("{tag} BAD nothing selected\r\n").into_bytes();
    };
    if command.starts_with("UID SEARCH") {
        let uids: Vec<String> = state.search_result.as_ref().map_or_else(
            || folder.mails.iter().map(|m| m.uid.to_string()).collect(),
            |fixed| fixed.iter().map(u32::to_string).collect(),
        );
        return format!("* SEARCH {}\r\n{tag} OK done\r\n", uids.join(" ")).into_bytes();
    }
    if let Some(rest) = command.strip_prefix("UID FETCH ") {
        return fetch_answer(folder, tag, rest);
    }
    format!("{tag} BAD unknown command\r\n").into_bytes()
}

fn fetch_answer(folder: &FakeFolder, tag: &str, rest: &str) -> Vec<u8> {
    let (set, query) = rest.split_once(' ').unwrap();
    let wanted: Vec<u32> = if set == "1:*" {
        folder.mails.iter().map(|mail| mail.uid).collect()
    } else {
        set.split(',').map(|uid| uid.parse().unwrap()).collect()
    };
    let mut answer = Vec::new();
    for (position, mail) in folder.mails.iter().enumerate() {
        if !wanted.contains(&mail.uid) {
            continue;
        }
        let seq = position + 1;
        if query.contains("BODY.PEEK[]") {
            answer.extend_from_slice(
                format!(
                    "* {seq} FETCH (UID {} INTERNALDATE \"17-Jul-2026 02:44:25 +0000\" BODY[] {{{}}}\r\n",
                    mail.uid,
                    mail.raw.len()
                )
                .as_bytes(),
            );
            answer.extend_from_slice(&mail.raw);
            answer.extend_from_slice(b")\r\n");
        } else {
            let labels = if query.contains("X-GM-LABELS") {
                let quoted: Vec<String> = mail
                    .labels
                    .iter()
                    .map(|label| {
                        if label.starts_with('\\') {
                            label.clone()
                        } else {
                            format!("\"{label}\"")
                        }
                    })
                    .collect();
                format!(" X-GM-LABELS ({})", quoted.join(" "))
            } else {
                String::new()
            };
            answer.extend_from_slice(
                format!(
                    "* {seq} FETCH (UID {} FLAGS ({}) RFC822.SIZE {}{labels})\r\n",
                    mail.uid,
                    mail.flags,
                    mail.raw.len()
                )
                .as_bytes(),
            );
        }
    }
    answer.extend_from_slice(format!("{tag} OK FETCH completed\r\n").as_bytes());
    answer
}
