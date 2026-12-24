//! Processes put together into the programs a user knows: a whole app with its
//! helpers, a command with everything it started, a system service by its
//! common name.

mod services;

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock};

pub use services::ServiceNote;

use crate::snapshot::TaskRow;

/// Also ends the walk through a parent chain that loops.
const MAX_ANCESTORS: usize = 32;
/// In place of a group for a process that is in none.
const NO_PROGRAM: usize = usize::MAX;
const MAX_SHOWN_ARGUMENT: usize = 24;
/// The app's own bundle name, so the app and what it simulates are one program.
const SIMULATOR: &str = "Simulator";

/// The name a task is grouped under: the process name without a closing
/// bracket part, so `Helper (Renderer)` and `Helper` are one program.
pub fn group_key(name: &str) -> &str {
    let trimmed = name.trim_end();
    if trimmed.ends_with(')') {
        if let Some(open) = trimmed.rfind(" (") {
            return trimmed[..open].trim_end();
        }
    }
    trimmed
}

/// What tells programs apart: a part of the system and a program of the user
/// may carry the same name, and must never be ended or counted as one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramKey {
    pub name: String,
    pub is_system: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProgramFacts {
    /// What is shown; with `is_system` the key.
    pub name: String,
    /// The script or sub-command.
    pub detail: Option<String>,
    /// Working folders of the members: the leading process's first, then the
    /// most frequent.
    pub folders: Vec<PathBuf>,
    /// The most frequent child process with another name, from two on.
    pub children: Option<(usize, String)>,
    pub service: Option<ServiceNote>,
    /// Belongs to the system and is not ended.
    pub is_system: bool,
    pub user: String,
    pub command: Arc<str>,
    pub program: Option<PathBuf>,
    /// Of the leading process, as is `start_time`.
    pub pid: u32,
    pub start_time: u64,
    /// The oldest start time any member tells, of the own user's members where
    /// there are some; 0 where none does.
    pub known_since: u64,
}

impl ProgramFacts {
    pub fn key(&self) -> ProgramKey {
        ProgramKey {
            name: self.name.clone(),
            is_system: self.is_system,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ProgramUse {
    /// Share of the whole computer, 0 to 100.
    pub cpu: f32,
    pub memory: u64,
    pub read: u64,
    pub written: u64,
    pub processes: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub facts: ProgramFacts,
    pub usage: ProgramUse,
    /// Positions in the tasks, the leading one first.
    pub members: Vec<usize>,
    /// Ended processes whose parent is a member and has not collected them. They are no members.
    pub zombies: u32,
}

struct Process<'a> {
    task: &'a TaskRow,
    name: &'a str,
    bundle: Option<String>,
    service: Option<(&'static str, ServiceNote)>,
}

impl<'a> Process<'a> {
    fn new(task: &'a TaskRow) -> Self {
        let name = readable_name(task);
        let program = task.program.as_deref();
        // Before the services: a simulated logd or mediaanalysisd is not the
        // one of this computer.
        if program.is_some_and(is_simulator_part) {
            return Self {
                task,
                name,
                bundle: Some(SIMULATOR.to_owned()),
                service: None,
            };
        }
        let bundle = program.and_then(outermost_bundle);
        let service = service_of(task, name, cfg!(target_os = "linux"));
        Self {
            task,
            name,
            bundle,
            service,
        }
    }

    /// Only starts another program, which is what the user sees running.
    fn is_wrapper(&self) -> bool {
        matches!(
            self.name,
            "lockf" | "env" | "nice" | "nohup" | "timeout" | "sudo" | "xargs" | "caffeinate"
        )
    }

    fn is_zombie(&self) -> bool {
        self.task.zombie
    }

    fn keeps_its_children_apart(&self) -> bool {
        self.task.pid <= 1
            || self.bundle.is_some()
            || self.service.is_some()
            || is_shell(self.name)
            || matches!(self.name, "init" | "services")
    }

    fn program_name(&self) -> String {
        if let Some((name, _)) = self.service {
            return name.to_owned();
        }
        if let Some(bundle) = &self.bundle {
            return bundle.clone();
        }
        match subcommand(self.name, &arguments(self.task)) {
            Some(sub) => format!("{} {sub}", self.name),
            None => self.name.to_owned(),
        }
    }

    fn detail(&self) -> Option<String> {
        if self.service.is_some() || self.bundle.is_some() || has_subcommands(self.name) {
            return None;
        }
        detail_of(self.name, &arguments(self.task))
    }

    fn is_system(&self) -> bool {
        if self.bundle.as_deref() == Some(SIMULATOR) {
            return false;
        }
        if let Some((_, note)) = self.service {
            return note != ServiceNote::Explorer;
        }
        let program = self.task.program.as_deref();
        if program.is_some_and(|path| {
            is_macos_system_path(path, cfg!(target_os = "macos"))
                || is_windows_core(path, self.task)
        }) {
            return true;
        }
        // macOS tells no path for many processes of other accounts.
        self.bundle.is_none()
            && is_unix_system_account(&self.task.user)
            && (program.is_none() || cfg!(target_os = "linux"))
    }
}

/// Whether this process by itself belongs to the system, whatever program it counts to.
pub fn is_system_task(task: &TaskRow) -> bool {
    Process::new(task).is_system()
}

/// Any program can call itself logd: a service is only what lies where the
/// system keeps its own. On Linux a process sets its name itself, so there the
/// file that runs is looked up, and the name only where no file is told.
fn service_of(task: &TaskRow, name: &str, linux: bool) -> Option<(&'static str, ServiceNote)> {
    let looked_up = match task.program.as_deref().filter(|_| linux) {
        Some(path) => path.file_name().and_then(|file| file.to_str())?,
        None => name,
    };
    services::lookup(looked_up).filter(|_| is_run_by_the_system(task))
}

fn plain_name(name: &str) -> &str {
    let key = group_key(name);
    let cut = key.len().saturating_sub(4);
    let without_extension = match (key.get(..cut), key.get(cut..)) {
        (Some(stem), Some(end)) if !stem.is_empty() && end.eq_ignore_ascii_case(".exe") => stem,
        _ => key,
    };
    // A login shell calls itself "-zsh".
    without_extension
        .strip_prefix('-')
        .unwrap_or(without_extension)
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|one| one.is_ascii_digit() || one == '.')
}

/// macOS names a process after the resolved file, which for a versioned install
/// behind a link is just "2.1.357".
fn readable_name(task: &TaskRow) -> &str {
    let name = plain_name(&task.name);
    if !(name.contains('.') && is_number(name)) {
        return name;
    }
    let called = task.command.split_whitespace().next().map(last_part);
    if let Some(word) = called.filter(|word| !is_number(word)) {
        return plain_name(word);
    }
    task.program
        .as_deref()
        .and_then(Path::parent)
        .and_then(|folders| {
            folders
                .components()
                .rev()
                .filter_map(|part| part.as_os_str().to_str())
                .find(|folder| !is_number(folder) && !matches!(*folder, "versions" | "bin" | "/"))
        })
        .unwrap_or(name)
}

fn is_simulator_part(program: &Path) -> bool {
    let runtime = program.starts_with("/Library/Developer/CoreSimulator/Volumes")
        && program
            .components()
            .any(|part| part.as_os_str() == "RuntimeRoot");
    runtime
        || program.starts_with("/Library/Developer/PrivateFrameworks/CoreSimulator.framework")
        || program == Path::new("/usr/libexec/CoreSimulatorBridge")
}

fn is_shell(name: &str) -> bool {
    const SHELLS: [&str; 14] = [
        "sh",
        "bash",
        "zsh",
        "fish",
        "dash",
        "tcsh",
        "nu",
        "pwsh",
        "powershell",
        "cmd",
        "login",
        "tmux",
        "screen",
        "sshd",
    ];
    let lowercase = name.to_ascii_lowercase();
    // The tmux server is named "tmux: server".
    SHELLS.contains(&lowercase.as_str()) || lowercase.starts_with("tmux:")
}

/// The outermost `.app` of the path, so helpers count to their app.
fn outermost_bundle(program: &Path) -> Option<String> {
    let mut parts = program.components();
    while let Some(part) = parts.next() {
        let Component::Normal(segment) = part else {
            continue;
        };
        let folder = segment.to_string_lossy();
        // The interpreter of a framework (Python.app) is not an app of its own.
        if folder.ends_with(".framework") {
            return None;
        }
        if let Some(name) = folder.strip_suffix(".app") {
            // The tools Xcode ships (git, clang) run without Xcode being open.
            if parts.as_path().starts_with("Contents/Developer") {
                continue;
            }
            return Some(name.to_owned());
        }
    }
    None
}

/// The path is the one the program was started by, and it can lead back out of a folder.
fn leads_back_out(path: &Path) -> bool {
    windows_text(path).split('/').any(|part| part == "..")
}

/// Where only the system, or an administrator, can put a program.
fn is_in_system_folder(path: &Path, system_root: &str) -> bool {
    if leads_back_out(path) {
        return false;
    }
    let is_unix_folder = [
        "/System",
        "/usr",
        "/sbin",
        "/lib",
        "/lib64",
        "/Library/Apple",
    ]
    .iter()
    .any(|folder| path.starts_with(folder));
    // Homebrew on an Intel Mac hands /usr/local to the user.
    if is_unix_folder {
        // A Mac finds the folder also when it is written in other letters.
        return !Path::new(&windows_text(path)).starts_with("/usr/local");
    }
    let text = windows_text(path);
    let root_text = windows_text(Path::new(system_root));
    let root = root_text.trim_end_matches('/');
    if let Some(below) = text
        .strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        // Every user may write there.
        return ![
            "temp/",
            "tasks/",
            "tracing/",
            "system32/spool/drivers/color/",
            "system32/spool/printers/",
            "system32/spool/servers/",
            "system32/tasks/",
            "system32/microsoft/crypto/rsa/machinekeys/",
            "system32/com/dmp/",
            "system32/fxstmp/",
            "registration/crmlog/",
            "syswow64/tasks/",
            "syswow64/com/dmp/",
            "syswow64/fxstmp/",
        ]
        .iter()
        .any(|open| below.starts_with(open));
    }
    root.split_once(':').is_some_and(|(drive, _)| {
        text.strip_prefix(drive)
            .and_then(|rest| rest.strip_prefix(":/"))
            .is_some_and(|folders| {
                [
                    "program files/windows defender/",
                    "programdata/microsoft/windows defender/",
                ]
                .iter()
                .any(|folder| folders.starts_with(folder))
            })
    })
}

/// `%SystemRoot%`, as Windows tells it.
fn system_root() -> &'static str {
    static ROOT: LazyLock<String> =
        LazyLock::new(|| std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned()));
    &ROOT
}

/// The systems tell no path for many processes of other accounts, so there the
/// account has to be one of the system's.
fn is_run_by_the_system(task: &TaskRow) -> bool {
    match task.program.as_deref() {
        Some(path) => is_in_system_folder(path, system_root()),
        None => {
            is_unix_system_account(&task.user)
                || is_windows_system_account(&task.user)
                // Windows does not even tell the account of its core processes,
                // while those of the own account can always be read.
                || (cfg!(windows) && task.user.is_empty())
        }
    }
}

/// Whether the list takes a program at this path for a part of the system.
pub fn is_system_program(path: &Path) -> bool {
    is_in_system_folder(path, system_root())
        || is_macos_system_path(path, cfg!(target_os = "macos"))
}

fn is_macos_system_path(path: &Path, macos: bool) -> bool {
    if leads_back_out(path) {
        return false;
    }
    // Only macOS keeps these to itself: elsewhere they hold the helpers that a
    // user's own programs start.
    if macos
        && ["/usr/libexec", "/usr/sbin", "/sbin"]
            .iter()
            .any(|folder| path.starts_with(folder))
    {
        return true;
    }
    let text = path.to_string_lossy();
    // Safari lies under a cryptex path that still holds "/System/Applications/".
    path.starts_with("/System")
        && !text.contains("/System/Applications/")
        && !text.contains("/Finder.app/")
}

fn windows_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn is_windows_core(path: &Path, task: &TaskRow) -> bool {
    let core = format!("{}/system32/", windows_text(Path::new(system_root())));
    !leads_back_out(path)
        && windows_text(path).starts_with(&core)
        && is_windows_system_account(&task.user)
}

fn is_windows_system_account(user: &str) -> bool {
    ["SYSTEM", "LOCAL SERVICE", "NETWORK SERVICE"].contains(&user.to_uppercase().as_str())
}

fn is_unix_system_account(user: &str) -> bool {
    matches!(
        user,
        "root" | "daemon" | "nobody" | "messagebus" | "syslog" | "polkitd" | "avahi" | "rtkit"
    ) || user.starts_with('_')
        || user.starts_with("systemd-")
}

/// The command line without the executable. It is joined with spaces, so the
/// known executable is cut off first: its path may hold spaces itself.
fn arguments(task: &TaskRow) -> Vec<&str> {
    let command = task.command.as_str();
    let path = task.program.as_deref();
    let full = path.and_then(Path::to_str);
    let file = path
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    let rest = [full, file, Some(task.name.as_str())]
        .into_iter()
        .flatten()
        .filter_map(|start| command.strip_prefix(start))
        .find(|rest| rest.is_empty() || rest.starts_with(' '))
        .or_else(|| command.split_once(' ').map(|(_, rest)| rest))
        .unwrap_or_default();
    rest.split_whitespace().collect()
}

fn is_secret(argument: &str) -> bool {
    let lowercase = argument.to_lowercase();
    ["=", "token", "key", "password", "passwd", "secret"]
        .iter()
        .any(|mark| lowercase.contains(mark))
        || (lowercase.contains("://") && lowercase.contains('@'))
}

fn showable(argument: &str) -> Option<String> {
    (!is_secret(argument)).then(|| argument.to_owned())
}

fn short_argument(argument: &str) -> Option<String> {
    if argument.starts_with('-') || argument.chars().count() > MAX_SHOWN_ARGUMENT {
        return None;
    }
    showable(argument)
}

fn has_subcommands(name: &str) -> bool {
    matches!(name, "cargo" | "git" | "docker" | "kubectl" | "brew")
}

fn subcommand<'a>(name: &str, arguments: &[&'a str]) -> Option<&'a str> {
    if !has_subcommands(name) {
        return None;
    }
    let mut rest = arguments.iter();
    while let Some(&argument) = rest.next() {
        if matches!(
            argument,
            "-C" | "-c"
                | "-n"
                | "-Z"
                | "-H"
                | "--context"
                | "--namespace"
                | "--config"
                | "--color"
                | "--git-dir"
                | "--work-tree"
                | "--manifest-path"
        ) {
            rest.next();
        } else if !argument.starts_with('-') && !argument.starts_with('+') {
            // Only what looks like a sub-command: never a path or a value.
            let looks_like_one = argument.len() <= MAX_SHOWN_ARGUMENT
                && argument.starts_with(|first: char| first.is_ascii_lowercase())
                && argument
                    .chars()
                    .all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-');
            return (looks_like_one && !is_secret(argument)).then_some(argument);
        }
    }
    None
}

fn is_runtime(name: &str) -> bool {
    let lowercase = name.to_ascii_lowercase();
    matches!(
        lowercase.as_str(),
        "node" | "bun" | "deno" | "ruby" | "java" | "php"
    ) || lowercase.strip_prefix("python").is_some_and(|version| {
        version
            .chars()
            .all(|one| one.is_ascii_digit() || one == '.')
    })
}

fn detail_of(name: &str, arguments: &[&str]) -> Option<String> {
    if is_runtime(name) {
        return script_of(name, arguments);
    }
    match arguments {
        ["run", script, ..] if matches!(name, "npm" | "yarn" | "pnpm") => run_script(script),
        [first, ..] => short_argument(first),
        [] => None,
    }
}

/// One process under its program: `rustc ncrs_files`, `cargo test`.
pub fn process_label(task: &TaskRow) -> String {
    let name = readable_name(task);
    let arguments = arguments(task);
    // The compiler's first argument says nothing about what it compiles.
    let compiled = arguments
        .iter()
        .skip_while(|argument| **argument != "--crate-name")
        .nth(1)
        .and_then(|argument| showable(argument));
    let added = compiled
        .or_else(|| subcommand(name, &arguments).map(str::to_owned))
        .or_else(|| detail_of(name, &arguments));
    match added {
        Some(words) => format!("{name} {words}"),
        None => name.to_owned(),
    }
}

fn run_script(script: &str) -> Option<String> {
    showable(script).map(|shown| format!("run {shown}"))
}

fn has_script_extension(argument: &str) -> bool {
    Path::new(argument)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension,
                "js" | "ts" | "mjs" | "cjs" | "jsx" | "tsx" | "py" | "rb" | "php" | "jar"
            )
        })
}

fn last_part(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The script, module or class a runtime runs.
fn script_of(runtime: &str, arguments: &[&str]) -> Option<String> {
    let mut at = 0;
    while let Some(&argument) = arguments.get(at) {
        at += 1;
        if argument == "-m" {
            return showable(arguments.get(at)?);
        }
        let is_java = runtime.eq_ignore_ascii_case("java");
        // `-p` is `--print` to node and bun, and `--module-path` to java.
        let prints = argument == "-p" && !is_java;
        if prints || matches!(argument, "-c" | "-e" | "--eval" | "--print") {
            return None;
        }
        if argument.starts_with('-') {
            let takes_value = matches!(
                argument,
                "-r" | "-I"
                    | "-W"
                    | "--require"
                    | "--import"
                    | "--loader"
                    | "-cp"
                    | "-classpath"
                    | "--class-path"
                    | "--module-path"
                    | "--add-opens"
                    | "--add-exports"
            ) || (is_java && argument == "-p")
                || (is_secret(argument) && !argument.contains('='));
            if takes_value {
                at += 1;
            }
            continue;
        }
        let following = arguments.get(at..).unwrap_or_default();
        if argument == "run" {
            let script = following.iter().find(|one| !one.starts_with('-'))?;
            return if has_script_extension(script) {
                showable(last_part(script))
            } else {
                run_script(script)
            };
        }
        // A path with spaces arrives in pieces; its end carries the extension.
        let script = if argument.starts_with('/') && !has_script_extension(argument) {
            following
                .iter()
                .take_while(|piece| !piece.starts_with(['-', '/']))
                .find(|piece| has_script_extension(piece))
                .copied()
                .unwrap_or(argument)
        } else {
            argument
        };
        let file = last_part(script);
        if file.starts_with("npm-cli") || matches!(file, "npm" | "yarn" | "yarn.js" | "pnpm") {
            return detail_of("npm", arguments.get(at..).unwrap_or_default());
        }
        // A Java class comes with its package in front.
        let is_class = runtime.eq_ignore_ascii_case("java") && !has_script_extension(file);
        let shown = if is_class {
            file.rsplit('.').next().unwrap_or(file)
        } else {
            file
        };
        return showable(shown);
    }
    None
}

/// The position of the process that stands for the program of `from`: the
/// topmost ancestor that does not keep its children apart.
fn leader_of(from: usize, processes: &[Process<'_>], by_pid: &HashMap<u32, usize>) -> usize {
    let Some(own) = processes.get(from) else {
        return from;
    };
    if own.bundle.is_some() || own.service.is_some() {
        return from;
    }
    let mut chain = vec![from];
    let mut current = own;
    while chain.len() <= MAX_ANCESTORS {
        let Some(&above) = current.task.parent.and_then(|pid| by_pid.get(&pid)) else {
            break;
        };
        let Some(parent) = processes.get(above) else {
            break;
        };
        // A younger "parent" got the pid of the real one after it had ended.
        if parent.keeps_its_children_apart() || parent.task.start_time > current.task.start_time {
            break;
        }
        if let Some(seen) = chain.iter().position(|&one| one == above) {
            // Every member of a loop has to arrive at the same leader.
            return chain
                .get(seen..)
                .unwrap_or_default()
                .iter()
                .copied()
                .min_by_key(|&one| processes.get(one).map(|process| process.task.pid))
                .unwrap_or(from);
        }
        chain.push(above);
        current = parent;
    }
    chain
        .iter()
        .rev()
        .copied()
        .find(|&one| !processes.get(one).is_some_and(Process::is_wrapper))
        .unwrap_or(from)
}

/// Whether `from` is `launchd_sim` or was started below it: what runs on a
/// simulated device counts to the Simulator, wherever its file lies.
fn runs_on_a_simulator(
    from: usize,
    processes: &[Process<'_>],
    by_pid: &HashMap<u32, usize>,
) -> bool {
    std::iter::successors(processes.get(from), |process| {
        let above = process.task.parent.and_then(|pid| by_pid.get(&pid))?;
        processes.get(*above)
    })
    .take(MAX_ANCESTORS)
    .any(|process| process.name == "launchd_sim")
}

/// For each process the one that names it: a wrapper stands for the first
/// program it started, everything else for itself.
fn stand_ins(processes: &[Process<'_>], by_pid: &HashMap<u32, usize>) -> Vec<usize> {
    let mut started: HashMap<usize, usize> = HashMap::new();
    for (position, process) in processes.iter().enumerate() {
        if process.is_zombie() {
            continue;
        }
        if let Some(&above) = process.task.parent.and_then(|pid| by_pid.get(&pid)) {
            // `tasks` comes in no order, so the first one started is picked by its start.
            let started_at = |one: usize| {
                processes
                    .get(one)
                    .map(|child| (child.task.start_time, child.task.pid))
            };
            let first = started.entry(above).or_insert(position);
            if started_at(position) < started_at(*first) {
                *first = position;
            }
        }
    }
    (0..processes.len())
        .map(|position| {
            let mut current = position;
            for _ in 0..MAX_ANCESTORS {
                if !processes.get(current).is_some_and(Process::is_wrapper) {
                    return current;
                }
                let Some(&below) = started.get(&current) else {
                    break;
                };
                current = below;
            }
            position
        })
        .collect()
}

/// The folders of `works_in`, the most used first; the first entry is the
/// leading process.
pub fn shared_folders<'a>(
    works_in: impl Iterator<Item = Option<&'a Path>>,
    home: Option<&Path>,
) -> Vec<PathBuf> {
    // Whether the leading process works there, then the count.
    let mut counts: HashMap<&Path, (bool, usize)> = HashMap::new();
    for (rank, works_here) in works_in.enumerate() {
        let Some(folder) = works_here else {
            continue;
        };
        let in_bundle = folder
            .components()
            .any(|part| part.as_os_str().to_string_lossy().ends_with(".app"));
        if folder.parent().is_none() || Some(folder) == home || in_bundle {
            continue;
        }
        let entry = counts.entry(folder).or_default();
        entry.0 |= rank == 0;
        entry.1 += 1;
    }
    let mut folders: Vec<(&Path, (bool, usize))> = counts.into_iter().collect();
    folders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    folders
        .into_iter()
        .map(|(folder, _)| folder.to_path_buf())
        .collect()
}

fn frequent_child(
    name: &str,
    members: &[usize],
    processes: &[Process<'_>],
    by_pid: &HashMap<u32, usize>,
    program_of: &[usize],
    program: usize,
) -> Option<(usize, String)> {
    let leader = processes.get(*members.first()?)?;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for process in members.iter().filter_map(|&one| processes.get(one)) {
        let has_parent_inside = process
            .task
            .parent
            .and_then(|pid| by_pid.get(&pid))
            .and_then(|&above| program_of.get(above))
            == Some(&program);
        // "Brave Browser Helper" is the app itself, not something it started.
        if has_parent_inside && process.name != leader.name && !process.name.starts_with(name) {
            *counts.entry(process.name).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|&(_, count)| count >= 2)
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(child, count)| (count, child.to_owned()))
}

/// The programs among the tasks, unsorted.
pub fn group_programs(tasks: &[TaskRow], cores: usize) -> Vec<Program> {
    group_with_home(tasks, cores, std::env::home_dir().as_deref())
}

fn group_with_home(tasks: &[TaskRow], cores: usize, home: Option<&Path>) -> Vec<Program> {
    let mut processes: Vec<Process<'_>> = tasks.iter().map(Process::new).collect();
    let by_pid: HashMap<u32, usize> = tasks
        .iter()
        .enumerate()
        .map(|(position, task)| (task.pid, position))
        .collect();
    let simulated: Vec<bool> = (0..processes.len())
        .map(|position| runs_on_a_simulator(position, &processes, &by_pid))
        .collect();
    for (process, _) in processes
        .iter_mut()
        .zip(simulated)
        .filter(|(_, is_simulated)| *is_simulated)
    {
        process.bundle = Some(SIMULATOR.to_owned());
        process.service = None;
    }
    let stand_in = stand_ins(&processes, &by_pid);
    let own_user = by_pid
        .get(&std::process::id())
        .and_then(|&own| tasks.get(own))
        .map(|task| task.user.as_str());

    let mut index_of_key: HashMap<ProgramKey, usize> = HashMap::new();
    let mut groups: Vec<(ProgramKey, Vec<usize>)> = Vec::new();
    let mut program_of: Vec<usize> = Vec::with_capacity(processes.len());
    for position in 0..processes.len() {
        if processes.get(position).is_some_and(Process::is_zombie) {
            program_of.push(NO_PROGRAM);
            continue;
        }
        let named = stand_in.get(position).copied().unwrap_or(position);
        let leader = leader_of(named, &processes, &by_pid);
        let key = processes.get(leader).map_or_else(
            || ProgramKey {
                name: String::new(),
                is_system: false,
            },
            |process| ProgramKey {
                name: process.program_name(),
                is_system: process.is_system(),
            },
        );
        let group = *index_of_key.entry(key).or_insert_with_key(|new_key| {
            groups.push((new_key.clone(), Vec::new()));
            groups.len() - 1
        });
        if let Some((_, members)) = groups.get_mut(group) {
            members.push(position);
        }
        program_of.push(group);
    }

    let mut zombies = vec![u32::MIN; groups.len()];
    for process in processes.iter().filter(|process| process.is_zombie()) {
        // The first process collects what it inherits, so it never leaves any behind.
        let left = process
            .task
            .parent
            .filter(|&pid| pid > 1)
            .and_then(|pid| by_pid.get(&pid))
            .and_then(|&above| program_of.get(above))
            .and_then(|&group| zombies.get_mut(group));
        if let Some(found) = left {
            *found += 1;
        }
    }

    groups
        .into_iter()
        .enumerate()
        .filter_map(|(index, (ProgramKey { name, is_system }, mut members))| {
            let is_wrapper = |one: usize| processes.get(one).is_some_and(Process::is_wrapper);
            let age = |one: usize| {
                processes
                    .get(one)
                    .map(|process| (process.task.start_time, process.task.pid))
            };
            // A wrapper does not lead, so what it runs is the first below it.
            let is_leading = |one: usize| {
                let above = processes
                    .get(one)
                    .and_then(|process| process.task.parent)
                    .and_then(|pid| by_pid.get(&pid));
                !is_wrapper(one)
                    && above.is_none_or(|&parent| {
                        is_wrapper(parent) || program_of.get(parent) != Some(&index)
                    })
            };
            let leading: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&one| is_leading(one))
                .collect();
            // A process of the own user speaks for the program before anybody
            // else's: it is what can be ended.
            let is_own = |one: usize| {
                processes
                    .get(one)
                    .is_some_and(|process| own_user == Some(process.task.user.as_str()))
            };
            let first = members
                .iter()
                .copied()
                .min_by_key(|&one| (!is_own(one), !is_leading(one), is_wrapper(one), age(one)))?;
            members.sort_by_key(|&one| (one != first, age(one).map(|(_, pid)| pid)));

            let leader = processes.get(first)?;
            // Said only where every leading process says the same.
            let detail = leader.detail().filter(|detail| {
                leading
                    .iter()
                    .filter_map(|&one| processes.get(one))
                    .all(|process| process.detail().as_ref() == Some(detail))
            });
            let mut usage = ProgramUse::default();
            for process in members.iter().filter_map(|&one| processes.get(one)) {
                let task = process.task;
                usage.cpu += task.cpu.unwrap_or(0.0);
                usage.memory += task.resident;
                usage.read += task.read_per_second.unwrap_or(0);
                usage.written += task.written_per_second.unwrap_or(0);
                usage.processes += 1;
            }
            usage.cpu /= cores.max(1) as f32;
            let children = frequent_child(&name, &members, &processes, &by_pid, &program_of, index);
            let facts = ProgramFacts {
                detail,
                folders: shared_folders(
                    members
                        .iter()
                        .map(|&member| processes.get(member)?.task.folder.as_deref()),
                    home,
                ),
                children,
                service: leader.service.map(|(_, note)| note),
                is_system,
                user: leader.task.user.clone(),
                command: leader.task.command.as_str().into(),
                program: leader.task.program.clone(),
                pid: leader.task.pid,
                start_time: leader.task.start_time,
                known_since: members
                    .iter()
                    .filter(|&&one| is_own(one) || !is_own(first))
                    .filter_map(|&one| processes.get(one))
                    .map(|process| process.task.start_time)
                    .filter(|&start| start > 0)
                    .min()
                    .unwrap_or_default(),
                name,
            };
            Some(Program {
                facts,
                usage,
                members,
                zombies: zombies.get(index).copied().unwrap_or_default(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
