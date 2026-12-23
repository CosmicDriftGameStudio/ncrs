use ncrs_ui_kit::history_graph::fits_gutter;

use super::*;
use crate::snapshot::{CpuInfo, Snapshot};
use crate::wording::as_in_berlin;

const DE: Language = Language::German;
// 2026-12-23 14:24:20 in Berlin.
const NOW: u64 = 1_798_032_260;
const ROOM: HeadRoom = HeadRoom {
    cpu: SCALE_GUTTER + 1200.0,
    side: SCALE_GUTTER + 600.0,
    strip: 160.0,
};

fn recorded(times: impl Iterator<Item = u64>, cpu: impl Fn(u64) -> f32) -> Recording {
    let mut recording = Recording::default();
    for at in times {
        let sample = Sample {
            at,
            cpu: cpu(at),
            ..Sample::default()
        };
        recording.history.push(sample, &[]);
    }
    recording
}

fn program(name: &str) -> ProgramFacts {
    ProgramFacts {
        name: name.to_owned(),
        detail: None,
        folders: Vec::new(),
        children: None,
        service: None,
        is_system: false,
        user: String::new(),
        command: "".into(),
        program: None,
        pid: 1,
        start_time: 0,
        known_since: 0,
    }
}

fn collected(recording: &Recording, span: Span, now: u64) -> HeadData {
    let looking = Looking {
        span,
        ..Looking::default()
    };
    HeadData::collect(recording, &looking, ROOM, &HeadFacts::default(), now, DE)
}

#[test]
fn a_scale_ends_at_the_next_round_number() {
    assert_eq!(nice_ceiling(0.0, NET_FLOOR), 1_000_000);
    assert_eq!(nice_ceiling(43_000_000.0, NET_FLOOR), 50_000_000);
    assert_eq!(nice_ceiling(1_100_000_000.0, DISK_FLOOR), 2_000_000_000);
    assert_eq!(nice_ceiling(20_000_000.0, DISK_FLOOR), 20_000_000);
    let scale = rate_scale(50_000_000, 'B', DE);
    assert_eq!(
        (scale.top.as_str(), scale.middle.as_str()),
        ("50 MB/s", "25")
    );
    let unit_scale = rate_scale(1_000_000_000, 'B', DE);
    assert_eq!(
        (unit_scale.top.as_str(), unit_scale.middle.as_str()),
        ("1 GB/s", "0,5")
    );
}

#[test]
fn every_text_of_a_scale_fits_beside_the_columns() {
    for lang in [DE, Language::English] {
        let memory = |bytes| wording::memory(bytes, lang);
        let labels = [
            lang.text(Msg::MonitorWaiting).to_owned(),
            memory(48 << 30),
            memory(512 << 30),
            memory(1_000 << 20),
            rate_scale(500_000_000, 'B', lang).top,
            rate_scale(2_000_000_000, 'b', lang).top,
            "100 %".to_owned(),
        ];
        for label in labels {
            assert!(fits_gutter(&label), "{label} is cut off");
        }
    }
}

#[test]
fn ticks_stand_at_full_local_times_and_end_with_now() {
    let now = as_in_berlin(NOW);
    let recording = Recording::default();
    for (span, first) in [
        (Span::TenMinutes, "14:15"),
        (Span::Hour, "13:30"),
        (Span::Day, "15:00"),
    ] {
        let ticks = collected(&recording, span, now).cpu.ticks;
        assert_eq!(ticks.first().map(|tick| tick.text.as_str()), Some(first));
        assert_eq!(ticks.last().map(|tick| tick.at), Some(1.0));
    }
}

#[test]
fn a_day_keeps_its_columns_between_two_measurements() {
    let recording = recorded((NOW - 3000..=NOW).step_by(2), |at| (at % 50) as f32);
    let before = collected(&recording, Span::Day, NOW).cpu;
    let after = collected(&recording, Span::Day, NOW + 2).cpu;
    assert_eq!(before.window, after.window);
    assert_eq!(before.up, after.up);
}

#[test]
fn a_name_stands_over_the_load_it_caused() {
    let mut recording = recorded((NOW - 600..=NOW).step_by(2), |at| {
        if at >= NOW - 300 {
            95.0
        } else {
            5.0
        }
    });
    let facts = program("cargo\u{202e} build");
    for at in (NOW - 600..=NOW).step_by(10) {
        let usage = ProgramUse {
            cpu: 61.0,
            ..ProgramUse::default()
        };
        recording
            .programs
            .push(at, 10, vec![(facts.clone(), usage)]);
    }
    let names = collected(&recording, Span::TenMinutes, NOW).cpu.names;
    assert_eq!(names.len(), 1);
    assert!(names
        .iter()
        .all(|name| !name.text.contains('\u{202e}') && name.from > 0.4 && name.to > 0.99));
}

#[test]
fn a_hole_is_sleep_and_the_time_before_the_recording_stays_empty() {
    let times = (NOW - 400..=NOW - 300).chain(NOW - 100..=NOW).step_by(2);
    let recording = recorded(times, |_| 1.0);
    let cpu = collected(&recording, Span::TenMinutes, NOW).cpu;
    let texts: Vec<&str> = cpu.gaps.iter().map(|gap| gap.text.as_str()).collect();
    assert_eq!(texts, [DE.text(Msg::MonitorAsleep)]);
    let first = cpu.hover.first().map_or("", String::as_str);
    assert!(first.ends_with(DE.text(Msg::MonitorNotRecorded)), "{first}");
}

#[test]
fn the_temperature_says_under_the_pointer_what_it_is() {
    let now = as_in_berlin(NOW);
    let mut recording = Recording::default();
    let sample = Sample {
        at: now,
        hottest: Some(76.0),
        ..Sample::default()
    };
    recording.history.push(sample, &[]);
    let data = collected(&recording, Span::TenMinutes, now);
    // Without graphics, the temperature fills the width of both strips.
    assert!(data.graphics.is_none());
    let hover = data
        .hottest
        .and_then(|(_, graph)| graph.hover.last().cloned());
    assert_eq!(
        hover.as_deref(),
        Some("heißester Messfühler:\n14:24  76 \u{b0}C")
    );
}

fn loaded_snapshot() -> Option<Snapshot> {
    Some(Snapshot {
        cpu: Some(CpuInfo {
            brand: String::new(),
            cores: 12,
            percent: None,
            per_core: Vec::new(),
            kinds: None,
        }),
        ..Snapshot::default()
    })
}

fn loaded(load: Option<[f32; 3]>) -> HeadData {
    let mut recording = Recording {
        latest: loaded_snapshot(),
        ..Recording::default()
    };
    for at in (NOW - 600..=NOW).step_by(2) {
        let sample = Sample {
            at,
            load,
            ..Sample::default()
        };
        recording.history.push(sample, &[]);
    }
    collected(&recording, Span::TenMinutes, NOW)
}

#[test]
fn what_waits_for_a_core_hangs_under_the_cpu_graph() {
    let busy = loaded(Some([68.0, 59.0, 29.0]));
    let below = busy.cpu.below.expect("56 wait");
    assert_eq!((below.series.max, below.top.as_str()), (72.0, "72"));
    assert_eq!(
        busy.load.as_ref().and_then(|load| load.means.as_deref()),
        Some("Last im Mittel: 5 min 59 \u{b7} 15 min 29")
    );
    assert!(below
        .series
        .columns
        .iter()
        .flatten()
        .all(|c| c.peak == 56.0));
    assert!(busy
        .cpu
        .hover
        .last()
        .is_some_and(|tip| tip.ends_with(", etwa 56 Aufgaben warten auf einen freien Kern")));
    assert!(busy.load.is_some_and(|load| load.queued.is_some()));
    let calm = loaded(Some([12.0, 12.0, 12.0]));
    assert!(calm.cpu.below.is_none());
    assert!(calm.load.is_some_and(|load| load.queued.is_none()));
}

#[test]
fn a_system_without_a_load_says_nothing_about_waiting() {
    let none = loaded(None);
    assert!(none.load.is_none());
    assert!(none.cpu.below.is_none());
}

#[test]
fn a_load_that_moves_hangs_columns_of_different_depth() {
    let mut recording = Recording {
        latest: loaded_snapshot(),
        ..Recording::default()
    };
    for at in (NOW - 600..=NOW).step_by(2) {
        let one = if at < NOW - 300 { 30.0 } else { 60.0 };
        let sample = Sample {
            at,
            load: Some([one, one, one]),
            ..Sample::default()
        };
        recording.history.push(sample, &[]);
    }
    let below = collected(&recording, Span::TenMinutes, NOW)
        .cpu
        .below
        .expect("they wait");
    let depths: Vec<f32> = below
        .series
        .columns
        .iter()
        .flatten()
        .map(|column| column.mean)
        .collect();
    assert_eq!(depths.first(), Some(&18.0));
    assert_eq!(depths.last(), Some(&48.0));
}

#[test]
fn a_long_span_names_mean_and_peak_under_the_pointer() {
    let mut recording = Recording {
        latest: loaded_snapshot(),
        ..Recording::default()
    };
    for (ago, cpu) in [(4, 12.0), (2, 12.0), (0, 99.0)] {
        let sample = Sample {
            at: NOW - ago,
            cpu,
            ..Sample::default()
        };
        recording.history.push(sample, &[]);
    }
    let tip = |span| {
        let data = collected(&recording, span, NOW);
        data.cpu
            .hover
            .into_iter()
            .rev()
            .find(|tip| tip.contains('%'))
            .expect("a measured column")
    };
    let short = tip(Span::TenMinutes);
    assert!(
        short.contains("CPU 99") && !short.contains("Schnitt"),
        "{short}"
    );
    let long = tip(Span::Day);
    assert!(
        long.contains("im Schnitt 41") && long.contains("Spitze 99"),
        "{long}"
    );
}

#[test]
fn a_computer_with_much_to_do_is_not_called_calm() {
    let said = |cpu: fn(u64) -> f32| {
        let recording = recorded((NOW - 600..=NOW).step_by(2), cpu);
        collected(&recording, Span::TenMinutes, NOW).verdict.lead
    };
    let calm = DE.text(Msg::MonitorVerdictCalm);
    let working = DE.text(Msg::MonitorVerdictWorking);
    assert_eq!(said(|_| 10.0), calm);
    assert_eq!(said(|_| 70.0), working);
    assert_eq!(said(|at| if at == NOW { 80.0 } else { 10.0 }), calm);
    let waiting = loaded(Some([14.0, 12.0, 12.0])).verdict.lead;
    assert_eq!(waiting, working);
    assert_eq!(loaded(Some([6.0, 6.0, 6.0])).verdict.lead, calm);
}

#[test]
fn a_drive_is_laid_on_a_program_only_when_it_moves_most_of_it() {
    let mut recording = recorded((NOW - 60..=NOW).step_by(2), |_| 5.0);
    let facts = program("editor");
    let mut named = |read| {
        let usage = ProgramUse {
            read,
            ..ProgramUse::default()
        };
        recording.programs = crate::program_history::ProgramHistory::default();
        recording
            .programs
            .push(NOW, 10, vec![(facts.clone(), usage)]);
        let looking = Looking::default();
        let sheet = Sheet {
            recording: &recording,
            looking: &looking,
            busy: Vec::new(),
            cores: None,
            now: NOW,
            lang: DE,
        };
        sheet.drive_use(NOW, "SSD".to_owned(), (800_000_000, 0))
    };
    let blamed = named(700_000_000);
    assert_eq!(blamed.program.as_deref(), Some("editor"));
    let unknown = named(12_000);
    assert_eq!((unknown.program, unknown.read), (None, 800_000_000));
}

#[test]
fn a_narrow_axis_keeps_its_times_while_they_move() {
    let recording = Recording::default();
    let times = |now| {
        let looking = Looking::default();
        let room = HeadRoom {
            side: SCALE_GUTTER + 300.0,
            ..ROOM
        };
        let data = HeadData::collect(&recording, &looking, room, &HeadFacts::default(), now, DE);
        let mut texts: Vec<String> = data
            .memory
            .ticks
            .into_iter()
            .map(|tick| tick.text)
            .collect();
        texts.pop();
        texts
    };
    let (before, after) = (times(NOW), times(NOW + 60));
    assert!(before.len() > 2);
    assert!(
        before.iter().skip(1).all(|time| after.contains(time)),
        "{before:?} {after:?}"
    );
}

#[test]
fn a_program_that_reads_far_more_than_the_copy_is_not_the_one_copying() {
    let (copying, greedy, idle) = (program("Finder"), program("ccusage"), program("Mail"));
    let moving = |read, written| ProgramUse {
        read,
        written,
        ..ProgramUse::default()
    };
    let named = |programs: &[(&ProgramFacts, ProgramUse)]| {
        copier(programs, 90_000_000).map(|facts| facts.name.clone())
    };
    let busy = (&greedy, moving(2_800_000_000, 0));
    let still = (&idle, moving(0, 600_000));
    // What the copy writes can show up later.
    let copy = (&copying, moving(90_000_000, 0));
    assert_eq!(named(&[busy, copy, still]).as_deref(), Some("Finder"));
    assert_eq!(named(&[busy, still]), None);
}
