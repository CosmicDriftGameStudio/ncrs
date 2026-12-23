use super::*;

const HOME: &str = "/Users/anna";

fn row(pid: u32, parent: u32, path: &str, command: &str) -> TaskRow {
    let name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned());
    TaskRow {
        pid,
        parent: Some(parent),
        start_time: u64::from(pid),
        name,
        user: "anna".into(),
        command: command.into(),
        program: path.starts_with('/').then(|| PathBuf::from(path)),
        ..TaskRow::default()
    }
}

fn in_folder(mut task: TaskRow, folder: &str) -> TaskRow {
    task.folder = Some(folder.into());
    task
}

fn grouped(tasks: &[TaskRow]) -> Vec<Program> {
    group_with_home(tasks, 12, Some(Path::new(HOME)))
}

fn named<'a>(programs: &'a [Program], name: &str) -> &'a Program {
    programs
        .iter()
        .find(|program| program.facts.name == name)
        .unwrap_or_else(|| panic!("no program {name}: {programs:#?}"))
}

fn terminal_with_shell() -> Vec<TaskRow> {
    vec![
        row(
            10,
            1,
            "/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal",
            "Terminal",
        ),
        row(11, 10, "/usr/bin/login", "login -pf anna"),
        row(12, 11, "/bin/zsh", "-zsh"),
    ]
}

#[test]
fn the_leading_processes_folder_comes_first() {
    let mut tasks = vec![in_folder(
        row(10, 1, "/opt/cargo", "cargo build"),
        "/Users/anna/code/ncrs",
    )];
    for pid in 11..14 {
        tasks.push(in_folder(
            row(pid, 10, "/opt/rustc", "rustc"),
            "/Users/anna/.cargo/registry/src/serde",
        ));
    }
    assert_eq!(
        grouped(&tasks)[0].facts.folders,
        [
            PathBuf::from("/Users/anna/code/ncrs"),
            PathBuf::from("/Users/anna/.cargo/registry/src/serde"),
        ]
    );
}

#[test]
fn the_tools_inside_xcode_are_not_xcode() {
    let git = "/Applications/Xcode.app/Contents/Developer/usr/bin/git";
    let simulator = "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator";
    let programs = grouped(&[
        row(10, 1, "/opt/cargo", "cargo build"),
        row(11, 10, git, "git fetch"),
        row(12, 1, simulator, simulator),
    ]);
    assert_eq!(named(&programs, "cargo build").usage.processes, 2);
    assert_eq!(named(&programs, "Simulator").usage.processes, 1);
    assert_eq!(programs.len(), 2);
}

#[test]
fn what_runs_in_the_simulator_is_the_simulator() {
    let runtime = "/Library/Developer/CoreSimulator/Volumes/iOS_23A/Library/Developer/CoreSimulator/Profiles/Runtimes/iOS.simruntime/Contents/Resources/RuntimeRoot";
    let paths = [
        "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator".to_owned(),
        format!("{runtime}/Applications/MobileSafari.app/MobileSafari"),
        format!("{runtime}/usr/libexec/logd"),
        format!("{runtime}/System/Library/PrivateFrameworks/MediaAnalysis.framework/mediaanalysisd"),
        "/Library/Developer/PrivateFrameworks/CoreSimulator.framework/Versions/A/XPCServices/com.apple.CoreSimulator.CoreSimulatorService.xpc/Contents/MacOS/com.apple.CoreSimulator.CoreSimulatorService".to_owned(),
        "/usr/libexec/CoreSimulatorBridge".to_owned(),
    ];
    let mut tasks: Vec<TaskRow> = (10..)
        .zip(&paths)
        .map(|(pid, path)| row(pid, 1, path, path))
        .collect();
    let own = "/Users/anna/Library/Developer/CoreSimulator/Devices/1B2C/data/Containers/Bundle/Application/9F/Meine.app/Meine";
    tasks.push(row(30, 1, own, own));
    let programs = grouped(&tasks);
    let simulated = named(&programs, "Simulator");
    assert_eq!(simulated.usage.processes, 6);
    assert_eq!(simulated.facts.service, None);
    assert!(!simulated.facts.is_system);
    assert_eq!(named(&programs, "Meine").usage.processes, 1);
    assert_eq!(programs.len(), 2);
}

#[test]
fn a_version_number_is_not_a_name() {
    let path = "/Users/anna/.local/share/claude/versions/2.1.357";
    for command in ["claude --resume", "/Users/anna/.local/bin/claude", path] {
        let programs = grouped(&[row(10, 1, path, command)]);
        assert_eq!(programs[0].facts.name, "claude", "{command}");
        assert_eq!(programs[0].facts.detail, None, "{command}");
    }
}

#[test]
fn what_cargo_starts_counts_to_cargo_build() {
    let mut tasks = terminal_with_shell();
    tasks.push(in_folder(
        row(
            20,
            12,
            "/Users/anna/.cargo/bin/cargo",
            "cargo build --release -p ncrs",
        ),
        "/Users/anna/code/ncrs",
    ));
    for pid in 21..34 {
        tasks.push(in_folder(
            row(
                pid,
                20,
                "/Users/anna/.rustup/bin/rustc",
                "rustc --crate-name x",
            ),
            "/Users/anna/code/ncrs",
        ));
    }
    let programs = grouped(&tasks);
    let build = named(&programs, "cargo build");
    assert_eq!(build.usage.processes, 14);
    assert_eq!(build.facts.pid, 20);
    assert_eq!(build.members.first(), Some(&3));
    assert_eq!(build.facts.children, Some((13, "rustc".into())));
    assert_eq!(
        build.facts.folders,
        [PathBuf::from("/Users/anna/code/ncrs")]
    );
    assert!(!build.facts.is_system);
    assert!(!named(&programs, "Terminal").facts.is_system);
    assert_eq!(named(&programs, "zsh").usage.processes, 1);
}

#[test]
fn a_node_child_counts_to_the_program_that_started_it() {
    let mut tasks = terminal_with_shell();
    tasks.push(row(20, 12, "/Users/anna/.local/bin/claude", "claude"));
    tasks.push(row(
        21,
        20,
        "/opt/homebrew/bin/node",
        "node /opt/mcp/index.js",
    ));
    let programs = grouped(&tasks);
    assert_eq!(named(&programs, "claude").usage.processes, 2);
}

#[test]
fn helpers_count_to_the_outermost_app() {
    let main = "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser";
    let helper = "/Applications/Brave Browser.app/Contents/Frameworks/Brave Browser Helper (Renderer).app/Contents/MacOS/Brave Browser Helper (Renderer)";
    let programs = grouped(&[
        row(10, 1, main, main),
        row(11, 10, helper, helper),
        row(12, 10, helper, helper),
    ]);
    assert_eq!(programs.len(), 1);
    let brave = named(&programs, "Brave Browser");
    assert_eq!(brave.usage.processes, 3);
    assert_eq!(brave.facts.detail, None);
    assert_eq!(brave.facts.children, None);
}

#[test]
fn a_loop_of_parents_ends_in_one_program() {
    let mut tasks = vec![
        row(10, 11, "/opt/one", "one"),
        row(11, 10, "/opt/two", "two"),
    ];
    tasks[1].start_time = tasks[0].start_time;
    let programs = grouped(&tasks);
    assert_eq!(programs.len(), 1);
    assert_eq!(programs[0].facts.name, "one");
}

#[test]
fn two_servers_of_one_name_are_one_row_with_both_folders() {
    let mut tasks = terminal_with_shell();
    for (pid, folder) in [(20, "/Users/anna/code/api"), (21, "/Users/anna/code/web")] {
        tasks.push(in_folder(
            row(
                pid,
                12,
                "/opt/homebrew/bin/node",
                "node server.js --port 4000",
            ),
            folder,
        ));
    }
    let programs = grouped(&tasks);
    let node = named(&programs, "node");
    assert_eq!(node.facts.detail.as_deref(), Some("server.js"));
    assert_eq!(node.facts.folders.len(), 2);
}

#[test]
fn home_and_the_root_folder_say_nothing() {
    let programs = grouped(&[
        in_folder(row(10, 1, "/opt/tool", "tool"), HOME),
        in_folder(row(11, 1, "/opt/tool", "tool"), "/"),
    ]);
    assert!(programs[0].facts.folders.is_empty());
}

#[test]
fn a_secret_argument_is_never_shown() {
    for command in [
        "tool API_TOKEN=abc",
        "tool hunter2-secret",
        "tool https://anna:pw@host",
        "node --api-key hunter2",
        "git -c user.password=hunter2",
    ] {
        let name = command.split(' ').next().unwrap();
        let programs = grouped(&[row(10, 1, &format!("/opt/{name}"), command)]);
        assert_eq!(programs[0].facts.name, name, "{command}");
        assert_eq!(programs[0].facts.detail, None, "{command}");
    }
}

#[test]
fn the_detail_names_the_script_or_class() {
    for (name, command, detail) in [
        ("node", "node --require ts-node server.js", "server.js"),
        ("node", "npm run dev", "run dev"),
        ("bun", "bun run dev", "run dev"),
        (
            "java",
            "java -cp a.jar org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.0",
            "GradleDaemon",
        ),
        ("python3", "python3 -m http.server", "http.server"),
        ("java", "java -p mods -m app/Main", "app/Main"),
    ] {
        let programs = grouped(&[row(10, 1, &format!("/opt/{name}"), command)]);
        assert_eq!(
            programs[0].facts.detail.as_deref(),
            Some(detail),
            "{command}"
        );
    }
}

#[test]
fn three_process_names_are_one_spotlight() {
    let folder = "/System/Library/Frameworks/CoreServices.framework/Versions/A/Support";
    let programs = grouped(&[
        row(10, 1, &format!("{folder}/mds"), "mds"),
        row(11, 1, &format!("{folder}/mds_stores"), "mds_stores"),
        row(
            12,
            1,
            &format!("{folder}/mdworker_shared"),
            "mdworker_shared",
        ),
    ]);
    assert_eq!(programs.len(), 1);
    let spotlight = named(&programs, "Spotlight");
    assert_eq!(spotlight.usage.processes, 3);
    assert_eq!(spotlight.facts.service, Some(ServiceNote::Spotlight));
    assert_eq!(spotlight.facts.children, None);
    assert!(spotlight.facts.is_system);
}

#[test]
fn finder_is_not_a_system_service() {
    let path = "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder";
    let programs = grouped(&[row(10, 1, path, path)]);
    assert!(!named(&programs, "Finder").facts.is_system);
}

#[test]
fn cpu_is_the_share_of_the_whole_computer() {
    let mut task = row(10, 1, "/opt/busy", "busy");
    task.cpu = Some(1200.0);
    assert_eq!(grouped(&[task])[0].usage.cpu, 100.0);
}

#[test]
fn a_name_alone_makes_no_system_service() {
    let of = |path: &str, user: &str, program: Option<&str>| {
        let mut task = row(10, 1, path, path);
        task.user = user.into();
        task.program = program.map(PathBuf::from);
        grouped(&[task]).remove(0).facts
    };
    let windows_task = |path: &str, user: &str| {
        let mut task = row(10, 1, "svchost.exe", path);
        task.user = user.into();
        task.program = Some(PathBuf::from(path));
        task
    };
    let windows = |path: &str, user: &str| grouped(&[windows_task(path, user)]).remove(0).facts;

    for facts in [
        of("/tmp/logd", "anna", Some("/tmp/logd")),
        of("/usr/local/bin/logd", "anna", Some("/usr/local/bin/logd")),
        of("logd", "anna", None),
        of("/usr/../tmp/logd", "anna", Some("/usr/../tmp/logd")),
        windows("C:\\Users\\anna\\svchost.exe", "anna"),
        windows("C:\\Users\\anna\\windows\\svchost.exe", "anna"),
    ] {
        assert!(!facts.is_system, "{facts:?}");
        assert_eq!(facts.service, None, "{facts:?}");
    }
    for facts in [
        of("/usr/libexec/logd", "root", Some("/usr/libexec/logd")),
        of("logd", "root", None),
        of("WindowServer", "_windowserver", None),
    ] {
        assert!(facts.is_system, "{facts:?}");
        assert!(facts.service.is_some(), "{facts:?}");
    }
    // Linux takes the file name of the path, and finds none in one with backslashes.
    for user in ["anna", "SYSTEM"] {
        let task = windows_task("C:\\Windows\\System32\\svchost.exe", user);
        assert!(service_of(&task, "svchost", false).is_some(), "{user}");
    }
}

fn ended(pid: u32, parent: u32) -> TaskRow {
    TaskRow {
        zombie: true,
        ..row(pid, parent, "<defunct>", "<defunct>")
    }
}

#[test]
fn an_ended_process_counts_for_the_program_that_left_it() {
    let mut tasks = terminal_with_shell();
    tasks.push(row(20, 1, "/opt/cogno", "cogno"));
    tasks.push(row(21, 20, "/opt/worker", "worker"));
    // Left by the child, by the leader, by the first process and by nobody known.
    tasks.extend([ended(30, 21), ended(31, 20), ended(32, 1), ended(33, 999)]);
    let programs = grouped(&tasks);
    let cogno = named(&programs, "cogno");
    assert_eq!(cogno.zombies, 2);
    assert_eq!(cogno.usage.processes, 2);
    assert_eq!(
        programs.iter().map(|program| program.zombies).sum::<u32>(),
        2
    );
    assert!(programs
        .iter()
        .all(|program| program.facts.name != "<defunct>"));
}

fn key(program: &Program) -> (&str, bool) {
    (program.facts.name.as_str(), program.facts.is_system)
}

#[test]
fn the_real_logd_and_one_in_tmp_are_two_programs() {
    let mut real = row(10, 1, "/usr/libexec/logd", "logd");
    real.user = "root".into();
    let programs = grouped(&[real, row(11, 1, "/tmp/logd", "/tmp/logd")]);
    let mut keys: Vec<_> = programs.iter().map(key).collect();
    keys.sort_unstable();
    assert_eq!(keys, [("logd", false), ("logd", true)]);
}

#[test]
fn photos_and_its_service_stay_apart_in_either_order_of_age() {
    let app = "/System/Applications/Photos.app/Contents/MacOS/Photos";
    let service =
        "/System/Library/PrivateFrameworks/PhotoLibraryServices.framework/Versions/A/Support/photolibraryd";
    for (app_pid, service_pid) in [(10, 11), (11, 10)] {
        let programs = grouped(&[
            row(app_pid, 1, app, app),
            row(service_pid, 1, service, service),
        ]);
        let mut keys: Vec<_> = programs
            .iter()
            .map(|program| (key(program), program.members.len()))
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, [(("Photos", false), 1), (("Photos", true), 1)]);
    }
}

#[test]
fn on_linux_a_name_alone_does_not_make_a_service() {
    let mut script = row(10, 1, "/usr/bin/python3", "systemd-x script.py");
    script.name = "systemd-x".into();
    assert_eq!(service_of(&script, "systemd-x", true), None);
    let journal = row(
        11,
        1,
        "/usr/lib/systemd/systemd-journald",
        "systemd-journald",
    );
    assert!(service_of(&journal, "systemd-journal", true).is_some());
    let mut unseen = row(12, 1, "systemd-logind", "systemd-logind");
    unseen.user = "root".into();
    assert!(service_of(&unseen, "systemd-logind", true).is_some());
}

#[test]
fn usr_local_is_the_users_however_it_is_written() {
    let inside = |path: &str| is_in_system_folder(Path::new(path), "C:\\Windows");
    assert!(inside("/usr/bin/true"));
    assert!(!inside("/usr/local/bin/tool"));
    assert!(!inside("/usr/LOCAL/bin/tool"));
}

#[test]
fn only_the_windows_folder_of_this_computer_is_the_systems() {
    let inside = |path: &str| is_in_system_folder(Path::new(path), "D:\\Windows");
    assert!(inside("D:\\Windows\\System32\\svchost.exe"));
    assert!(inside(
        "D:\\ProgramData\\Microsoft\\Windows Defender\\Platform\\MsMpEng.exe"
    ));
    assert!(inside("D:\\Program Files\\Windows Defender\\MsMpEng.exe"));
    assert!(!inside("D:\\Windows\\Temp\\svchost.exe"));
    assert!(!inside("D:\\Windows\\Tasks\\svchost.exe"));
    assert!(!inside("D:\\Windows\\Tracing\\svchost.exe"));
    assert!(!inside(
        "D:\\Windows\\System32\\spool\\drivers\\color\\svchost.exe"
    ));
    for open in [
        "System32\\spool\\PRINTERS",
        "System32\\spool\\SERVERS",
        "System32\\Tasks",
        "System32\\Microsoft\\Crypto\\RSA\\MachineKeys",
        "System32\\com\\dmp",
        "System32\\FxsTmp",
        "Registration\\CRMLog",
        "SysWOW64\\Tasks",
        "SysWOW64\\com\\dmp",
        "SysWOW64\\FxsTmp",
    ] {
        assert!(
            !inside(&format!("D:\\Windows\\{open}\\svchost.exe")),
            "{open}"
        );
    }
    assert!(!inside("C:\\Windows\\System32\\svchost.exe"));
    assert!(!inside("C:\\Program Files\\Windows Defender\\MsMpEng.exe"));
    assert!(!inside("D:\\Windowsold\\svchost.exe"));
    assert!(!inside("D:\\Windows\\System32\\..\\Temp\\svchost.exe"));
}

#[test]
fn only_macos_keeps_the_helper_folders_to_itself() {
    for path in ["/usr/libexec/gvfsd", "/usr/sbin/tcpdump", "/sbin/agetty"] {
        assert!(is_macos_system_path(Path::new(path), true), "{path}");
        assert!(!is_macos_system_path(Path::new(path), false), "{path}");
    }
    let led_out = "/usr/libexec/../../Users/anna/tool";
    assert!(!is_macos_system_path(Path::new(led_out), true));
}

#[test]
fn a_wrapper_gives_its_name_to_what_it_runs() {
    let mut tasks = terminal_with_shell();
    tasks.push(row(20, 12, "/usr/bin/lockf", "lockf /tmp/lock cargo test"));
    tasks.push(row(21, 20, "/opt/cargo", "cargo test"));
    tasks.push(row(22, 21, "/opt/rustc", "rustc"));
    let programs = grouped(&tasks);
    let cargo = named(&programs, "cargo test");
    assert_eq!(cargo.facts.pid, 21);
    assert_eq!(cargo.usage.processes, 3);

    tasks.truncate(4);
    named(&grouped(&tasks), "lockf");
}

#[test]
fn a_wrapper_with_several_children_takes_the_name_of_the_first_started() {
    let mut tasks = terminal_with_shell();
    tasks.push(row(20, 12, "/usr/bin/xargs", "xargs -P 2"));
    tasks.push(row(21, 20, "/opt/first", "first"));
    tasks.push(row(22, 20, "/opt/second", "second"));
    for _ in 0..2 {
        let programs = grouped(&tasks);
        assert!(programs
            .iter()
            .any(|program| program.facts.name == "first" && program.usage.processes == 2));
        tasks.reverse();
    }
}

#[test]
fn what_node_only_prints_is_no_script() {
    for command in ["node -p process.version", "bun -p 1+1"] {
        let name = command.split(' ').next().expect("a name");
        let programs = grouped(&[row(10, 1, &format!("/opt/{name}"), command)]);
        assert_eq!(programs[0].facts.detail, None, "{command}");
    }
}

#[test]
fn what_runs_below_a_simulated_device_is_the_simulator() {
    let programs = grouped(&[
        row(30, 1, "launchd_sim", "launchd_sim"),
        row(31, 30, "/Users/anna/device/Some.app/Some", "Some"),
        row(32, 31, "/usr/libexec/logd", "logd"),
    ]);
    assert_eq!(programs.len(), 1, "{programs:#?}");
    assert_eq!(named(&programs, SIMULATOR).usage.processes, 3);
}

#[test]
fn a_start_that_is_not_told_does_not_date_the_group() {
    let mut unknown = row(10, 1, "/opt/cargo", "cargo build");
    unknown.start_time = 0;
    let programs = grouped(&[unknown, row(11, 10, "/opt/rustc", "rustc")]);
    assert_eq!(programs[0].facts.known_since, 11);
}
