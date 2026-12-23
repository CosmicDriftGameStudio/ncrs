//! The one sentence at the head of the page: whether there is something to
//! do. Fixed rules, at most the most important statement plus a full disk.

use crate::copying::{Brake, CopySeen};
use crate::page::SortKey;
use ncrs_i18n::{fill_template, Language, Msg};

use crate::wording;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerdictTone {
    Calm,
    Busy,
    #[default]
    Resting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerdictPart {
    Text(String),
    Strong(String),
    Note(String),
    OpenActivityMonitor,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Verdict {
    pub tone: VerdictTone,
    pub lead: String,
    pub parts: Vec<VerdictPart>,
    /// The program the sentence names; the list opens on it.
    pub program: Option<String>,
    /// The orders of the list by what the sentence speaks of; only in these it opens there.
    pub program_sorts: &'static [SortKey],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Culprit {
    pub name: String,
    pub is_system: bool,
    /// Share of the whole computer.
    pub cpu: f32,
}

/// Who uses a drive. With a program the rates are its own, else the drive's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveUse {
    pub drive: String,
    pub program: Option<String>,
    pub read: u64,
    pub written: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullDrive {
    pub name: String,
    pub free: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NowSeen {
    /// The program holding the most memory and how much, while it runs short.
    pub memory_short: Option<Option<(String, u64)>>,
    /// Seconds the running load has lasted.
    pub busy_for: Option<u64>,
    /// How many times more is to run than the cores can.
    pub overbooked: Option<u32>,
    pub cpu: f32,
    /// The cores have much to do or something waits for them, short of an overload.
    pub working: bool,
    pub cpu_program: Option<Culprit>,
    /// A copy from one drive to another.
    pub copy: Option<CopySeen>,
    pub drive_busy: Option<DriveUse>,
    pub own_copy_rate: Option<u64>,
    pub full_drive: Option<FullDrive>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PastSeen {
    Asleep,
    NotRecorded,
    Measured {
        cpu: f32,
        busy: bool,
        cpu_program: Option<Culprit>,
        drive_busy: Option<DriveUse>,
        memory_short: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum VerdictInput {
    Measuring,
    Now(NowSeen),
    Past {
        at: u64,
        now: u64,
        with_seconds: bool,
        seen: PastSeen,
    },
}

pub fn verdict(input: &VerdictInput, sandboxed: bool, lang: Language) -> Verdict {
    match input {
        VerdictInput::Measuring => Verdict {
            tone: VerdictTone::Resting,
            lead: lang.text(Msg::MonitorVerdictMeasuring).to_owned(),
            parts: Vec::new(),
            program: None,
            program_sorts: &[],
        },
        VerdictInput::Now(seen) => now_verdict(seen, sandboxed, lang),
        VerdictInput::Past {
            at,
            now,
            with_seconds,
            seen,
        } => {
            let lead = format!(
                "{}, {}.",
                wording::moment(*at, *now, *with_seconds, lang),
                wording::ago(*at, *now, lang)
            );
            past_verdict(lead, seen, sandboxed, lang)
        }
    }
}

fn filled(msg: Msg, key: &str, value: &str, lang: Language) -> String {
    fill_template(lang.text(msg), &[(key, value)])
}

fn share(msg: Msg, part: f32, whole: f32, lang: Language) -> VerdictPart {
    VerdictPart::Text(fill_template(
        lang.text(msg),
        &[
            ("{part}", &format!("{:.0}", part.min(whole))),
            ("{whole}", &format!("{whole:.0}")),
        ],
    ))
}

/// The stronger of the two directions.
fn transfer(used: &DriveUse, reads: Msg, writes: Msg, lang: Language) -> VerdictPart {
    let (msg, per_second) = if used.read >= used.written {
        (reads, used.read)
    } else {
        (writes, used.written)
    };
    let rate = wording::rate(per_second, false, lang);
    VerdictPart::Text(filled(msg, "{rate}", &rate, lang))
}

/// Which side holds a copy up is only added where it is clear.
fn copying(copy: &CopySeen, parts: &mut Vec<VerdictPart>, lang: Language) -> String {
    let named = [("{from}", copy.from.as_str()), ("{to}", copy.to.as_str())];
    if let Some(brake) = copy.brake {
        let msg = match brake {
            Brake::From => Msg::MonitorVerdictCopyFromBrakes,
            Brake::To => Msg::MonitorVerdictCopyToBrakes,
        };
        parts.push(VerdictPart::Text(fill_template(lang.text(msg), &named)));
        if copy.brake_is_external {
            let advice = lang.text(Msg::MonitorVerdictCopyCable).to_owned();
            parts.push(VerdictPart::Text(advice));
        }
    }
    let rate = wording::rate(copy.per_second, false, lang);
    let (msg, program) = match &copy.program {
        Some(program) => (Msg::MonitorVerdictCopyBy, program.as_str()),
        None => (Msg::MonitorVerdictCopy, ""),
    };
    let [from, to] = named;
    fill_template(
        lang.text(msg),
        &[("{program}", program), from, to, ("{rate}", &rate)],
    )
}

fn now_verdict(seen: &NowSeen, sandboxed: bool, lang: Language) -> Verdict {
    let mut parts = Vec::new();
    let mut named = None;
    let mut sorts: &'static [SortKey] = &[];
    let lead = if let Some(largest) = &seen.memory_short {
        match largest {
            Some((name, size)) => {
                named = Some(name.clone());
                sorts = &[SortKey::Memory, SortKey::Growth];
                let held = wording::memory(*size, lang);
                parts.push(VerdictPart::Strong(name.clone()));
                parts.push(VerdictPart::Text(filled(
                    Msg::MonitorVerdictMemoryBy,
                    "{size}",
                    &held,
                    lang,
                )));
            }
            None if sandboxed && cfg!(target_os = "macos") => {
                parts.push(VerdictPart::OpenActivityMonitor);
            }
            None => {}
        }
        Some(lang.text(Msg::MonitorVerdictMemory).to_owned())
    } else if let Some(busy_for) = seen.busy_for {
        let program = seen.cpu_program.as_ref().filter(|_| !sandboxed);
        if let Some(busiest) = program {
            named = Some(busiest.name.clone());
            sorts = &[SortKey::Cpu];
            parts.push(VerdictPart::Strong(busiest.name.clone()));
            parts.push(share(Msg::MonitorVerdictCpuBy, busiest.cpu, seen.cpu, lang));
        }
        let advice = match program {
            Some(busiest) if busiest.is_system => Msg::MonitorVerdictWaitSystem,
            Some(_) => Msg::MonitorVerdictWait,
            None => Msg::MonitorVerdictWaitUnknown,
        };
        parts.push(VerdictPart::Text(lang.text(advice).to_owned()));
        if program.is_none() && cfg!(target_os = "macos") {
            parts.push(VerdictPart::OpenActivityMonitor);
        }
        if sandboxed {
            let culprit = lang.text(Msg::MonitorCulpritUnderCpu).to_owned();
            parts.push(VerdictPart::Text(culprit));
        }
        let time = wording::duration(busy_for);
        // The App Store sentence is longer by its button; the factor would push its end off the line.
        Some(match seen.overbooked.filter(|_| !sandboxed) {
            Some(times) => fill_template(
                lang.text(Msg::MonitorVerdictCpuOverbooked),
                &[("{time}", &time), ("{n}", &times.to_string())],
            ),
            None => filled(Msg::MonitorVerdictCpu, "{time}", &time, lang),
        })
    } else if let Some(copy) = &seen.copy {
        named.clone_from(&copy.program);
        sorts = &[SortKey::Read, SortKey::Written];
        Some(copying(copy, &mut parts, lang))
    } else if let Some(used) = &seen.drive_busy {
        if let Some(program) = &used.program {
            named = Some(program.clone());
            sorts = &[SortKey::Read, SortKey::Written];
            parts.push(VerdictPart::Strong(program.clone()));
            parts.push(transfer(
                used,
                Msg::MonitorVerdictReads,
                Msg::MonitorVerdictWrites,
                lang,
            ));
        }
        Some(filled(
            Msg::MonitorVerdictDriveBusy,
            "{drive}",
            &used.drive,
            lang,
        ))
    } else {
        seen.own_copy_rate.map(|per_second| {
            let rate = wording::rate(per_second, false, lang);
            filled(Msg::MonitorVerdictCopying, "{rate}", &rate, lang)
        })
    };

    let (tone, first) = match (lead, seen.full_drive.as_ref()) {
        (Some(said), drive) => {
            if let Some(full) = drive {
                parts.push(VerdictPart::Strong(full.name.clone()));
                parts.push(VerdictPart::Text(
                    lang.text(Msg::MonitorVerdictDriveFullToo).to_owned(),
                ));
            }
            (VerdictTone::Busy, said)
        }
        (None, Some(full)) => {
            let free = wording::bytes(full.free, lang);
            let text = filled(Msg::MonitorVerdictDriveFull, "{free}", &free, lang);
            if !seen.working {
                parts.push(VerdictPart::Text(
                    lang.text(Msg::MonitorVerdictCalmElse).to_owned(),
                ));
            }
            (VerdictTone::Busy, format!("{} {text}", full.name))
        }
        (None, None) => {
            parts.push(VerdictPart::Text(
                lang.text(Msg::MonitorVerdictCalmMore).to_owned(),
            ));
            let said = if seen.working {
                Msg::MonitorVerdictWorking
            } else {
                Msg::MonitorVerdictCalm
            };
            (VerdictTone::Calm, lang.text(said).to_owned())
        }
    };
    Verdict {
        tone,
        lead: first,
        parts,
        program: named,
        program_sorts: sorts,
    }
}

fn past_verdict(lead: String, seen: &PastSeen, sandboxed: bool, lang: Language) -> Verdict {
    let text = |msg: Msg| VerdictPart::Text(lang.text(msg).to_owned());
    let PastSeen::Measured {
        cpu,
        busy,
        cpu_program,
        drive_busy,
        memory_short,
    } = seen
    else {
        let msg = if *seen == PastSeen::Asleep {
            Msg::MonitorVerdictAsleep
        } else {
            Msg::MonitorVerdictNotRecorded
        };
        return Verdict {
            tone: VerdictTone::Resting,
            lead,
            parts: vec![text(msg)],
            program: None,
            program_sorts: &[],
        };
    };
    let mut tone = VerdictTone::Busy;
    let mut parts = Vec::new();
    let mut named = None;
    let mut sorts: &'static [SortKey] = &[];
    if *busy {
        match cpu_program.as_ref().filter(|_| !sandboxed) {
            Some(program) => {
                named = Some(program.name.clone());
                sorts = &[SortKey::Cpu];
                parts.push(text(Msg::MonitorVerdictPastCpu));
                parts.push(VerdictPart::Strong(program.name.clone()));
                parts.push(share(Msg::MonitorVerdictPastCpuBy, program.cpu, *cpu, lang));
            }
            None => {
                // The sentence goes on with the program; without one it ends here.
                let cut = lang.text(Msg::MonitorVerdictPastCpu).trim_end_matches(',');
                parts.push(VerdictPart::Text(format!("{cut}.")));
            }
        }
    } else if let Some(used) = drive_busy {
        named.clone_from(&used.program);
        sorts = &[SortKey::Read, SortKey::Written];
        let subject = used
            .program
            .clone()
            .unwrap_or_else(|| lang.text(Msg::MonitorDisk).to_owned());
        parts.push(VerdictPart::Strong(subject));
        parts.push(transfer(
            used,
            Msg::MonitorVerdictPastReads,
            Msg::MonitorVerdictPastWrites,
            lang,
        ));
    } else if *memory_short {
        parts.push(text(Msg::MonitorVerdictPastMemory));
    } else {
        tone = VerdictTone::Calm;
        parts.push(text(Msg::MonitorVerdictPastCalm));
    }
    if !sandboxed {
        parts.push(VerdictPart::Note(
            lang.text(Msg::MonitorVerdictPastNote).to_owned(),
        ));
    }
    Verdict {
        tone,
        lead,
        parts,
        program: named,
        program_sorts: sorts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [Language; 2] = [Language::German, Language::English];
    // 2026-12-23 14:24:20 in Berlin, the zone of `.cargo/config.toml`.
    const NOW: u64 = 1_798_032_260;

    fn sentence(verdict: &Verdict) -> String {
        let mut sentence = verdict.lead.clone();
        for part in &verdict.parts {
            sentence.push(' ');
            match part {
                VerdictPart::Text(text) | VerdictPart::Strong(text) | VerdictPart::Note(text) => {
                    sentence.push_str(text)
                }
                VerdictPart::OpenActivityMonitor => sentence.push_str("[button]"),
            }
        }
        sentence
    }

    fn everything() -> NowSeen {
        NowSeen {
            memory_short: Some(Some(("Java".to_owned(), 9_000_000_000))),
            busy_for: Some(360),
            overbooked: Some(6),
            cpu: 87.0,
            working: true,
            cpu_program: Some(Culprit {
                name: "cargo build".to_owned(),
                is_system: false,
                cpu: 61.0,
            }),
            copy: None,
            drive_busy: Some(DriveUse {
                drive: "Macintosh HD".to_owned(),
                program: Some("ccusage".to_owned()),
                read: 1_100_000_000,
                written: 5,
            }),
            own_copy_rate: Some(200_000_000),
            full_drive: Some(FullDrive {
                name: "Macintosh HD".to_owned(),
                free: 47_000_000_000,
            }),
        }
    }

    #[test]
    fn the_most_important_is_said_and_the_full_disk_after_it() {
        for lang in LANGUAGES {
            let mut seen = everything();
            let leads = [
                lang.text(Msg::MonitorVerdictMemory).to_owned(),
                filled(Msg::MonitorVerdictCpuOverbooked, "{time}", "6 min", lang)
                    .replace("{n}", "6"),
                filled(
                    Msg::MonitorVerdictDriveBusy,
                    "{drive}",
                    "Macintosh HD",
                    lang,
                ),
                filled(
                    Msg::MonitorVerdictCopying,
                    "{rate}",
                    &wording::rate(200_000_000, false, lang),
                    lang,
                ),
            ];
            for (rule, lead) in leads.iter().enumerate() {
                let said = verdict(&VerdictInput::Now(seen.clone()), false, lang);
                assert_eq!(&said.lead, lead);
                assert_eq!(said.tone, VerdictTone::Busy);
                assert!(said
                    .parts
                    .contains(&VerdictPart::Strong("Macintosh HD".to_owned())));
                assert!(!sentence(&said).contains('{'), "{}", sentence(&said));
                match rule {
                    0 => seen.memory_short = None,
                    1 => seen.busy_for = None,
                    2 => seen.drive_busy = None,
                    _ => {}
                }
            }
            seen.own_copy_rate = None;
            let full_only = verdict(&VerdictInput::Now(seen.clone()), false, lang);
            assert!(full_only.lead.starts_with("Macintosh HD "));
            assert_eq!(full_only.tone, VerdictTone::Busy);
            let calm_else = lang.text(Msg::MonitorVerdictCalmElse);
            assert!(!sentence(&full_only).contains(calm_else));
            seen.working = false;
            let full_and_calm = verdict(&VerdictInput::Now(seen.clone()), false, lang);
            assert!(sentence(&full_and_calm).contains(calm_else));
            seen.full_drive = None;
            seen.working = true;
            let working = verdict(&VerdictInput::Now(seen.clone()), false, lang);
            assert_eq!(working.tone, VerdictTone::Calm);
            assert_eq!(working.lead, lang.text(Msg::MonitorVerdictWorking));
            seen.working = false;
            let calm = verdict(&VerdictInput::Now(seen), false, lang);
            assert_eq!(calm.tone, VerdictTone::Calm);
            assert_eq!(calm.lead, lang.text(Msg::MonitorVerdictCalm));
        }
    }

    #[test]
    fn a_busy_cpu_without_a_queue_is_only_said_to_be_busy() {
        let seen = NowSeen {
            memory_short: None,
            overbooked: None,
            ..everything()
        };
        for lang in LANGUAGES {
            assert_eq!(
                verdict(&VerdictInput::Now(seen.clone()), false, lang).lead,
                filled(Msg::MonitorVerdictCpu, "{time}", "6 min", lang),
            );
        }
    }

    #[test]
    fn a_copy_comes_after_a_busy_cpu_and_before_a_busy_drive() {
        let lang = Language::German;
        let mut seen = NowSeen {
            memory_short: None,
            copy: Some(CopySeen {
                from: "Macintosh HD".to_owned(),
                to: "T7 Fotos".to_owned(),
                per_second: 90_000_000,
                brake: Some(Brake::To),
                brake_is_external: false,
                program: None,
            }),
            ..everything()
        };
        let cpu_first = verdict(&VerdictInput::Now(seen.clone()), false, lang);
        assert!(!sentence(&cpu_first).contains("T7 Fotos"));
        seen.busy_for = None;
        seen.full_drive = None;
        let copy = verdict(&VerdictInput::Now(seen.clone()), false, lang);
        assert_eq!(
            sentence(&copy),
            "Kopie von Macintosh HD auf T7 Fotos: 90 MB/s. \
             T7 Fotos bremst: voll ausgelastet, Macintosh HD hat noch Luft."
        );
        assert_eq!(copy.tone, VerdictTone::Busy);
        if let Some(seen_copy) = &mut seen.copy {
            seen_copy.program = Some("Finder".to_owned());
            seen_copy.brake = Some(Brake::From);
            seen_copy.brake_is_external = true;
        }
        let named = verdict(&VerdictInput::Now(seen), false, lang);
        assert_eq!(named.program.as_deref(), Some("Finder"));
        assert_eq!(
            sentence(&named),
            "Finder kopiert von Macintosh HD auf T7 Fotos: 90 MB/s. \
             Macintosh HD bremst: voll ausgelastet, T7 Fotos hat noch Luft. \
             Anderes Kabel oder anderer Anschluss kann helfen."
        );
    }

    #[test]
    fn a_system_part_or_no_program_changes_the_advice() {
        let lang = Language::German;
        let mut seen = NowSeen {
            memory_short: None,
            ..everything()
        };
        if let Some(program) = &mut seen.cpu_program {
            program.is_system = true;
        }
        let system = verdict(&VerdictInput::Now(seen.clone()), false, lang);
        assert!(sentence(&system).contains(lang.text(Msg::MonitorVerdictWaitSystem)));
        let store = verdict(&VerdictInput::Now(seen), true, lang);
        assert_eq!(
            store.parts.contains(&VerdictPart::OpenActivityMonitor),
            cfg!(target_os = "macos")
        );
        assert!(!sentence(&store).contains("cargo build"));
    }

    #[test]
    fn the_past_says_what_was_and_that_the_figures_are_old() {
        let now = crate::wording::as_in_berlin(NOW);
        for lang in LANGUAGES {
            let drive_busy = everything().drive_busy;
            let measured = |busy, used, memory_short| PastSeen::Measured {
                cpu: 87.0,
                busy,
                cpu_program: everything().cpu_program,
                drive_busy: used,
                memory_short,
            };
            for seen in [
                measured(true, drive_busy.clone(), true),
                measured(false, drive_busy.clone(), true),
                measured(false, None, true),
                measured(false, None, false),
                PastSeen::Asleep,
                PastSeen::NotRecorded,
            ] {
                let input = VerdictInput::Past {
                    at: now - 420,
                    now,
                    with_seconds: true,
                    seen: seen.clone(),
                };
                for sandboxed in [false, true] {
                    let said = verdict(&input, sandboxed, lang);
                    assert!(said.lead.starts_with("14:17:20, "), "{}", said.lead);
                    assert!(!sentence(&said).contains('{'), "{}", sentence(&said));
                    let gap = matches!(seen, PastSeen::Asleep | PastSeen::NotRecorded);
                    let noted = matches!(said.parts.last(), Some(VerdictPart::Note(_)));
                    assert_eq!(noted, !gap && !sandboxed);
                }
            }
        }
    }
}
