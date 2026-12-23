//! What the page does for fun: hidden words and faces, and who walks when.

use std::time::{Duration, Instant};

use ncrs_ui_kit::history_graph::Column;
use ncrs_ui_kit::pixel_words::{Glyph, HiddenWord, Walk, Walker};

const SHORT_WORD: [Glyph; 4] = [Glyph::N, Glyph::C, Glyph::R, Glyph::S];
const SECTION_SECONDS: u64 = 600;
/// Longer than the widest graph takes to cross.
const WALK_AT_MOST: Duration = Duration::from_secs(60);
const FIRST_WALK_AFTER_SECONDS: u64 = 40;

/// Who may walk now. The caller starts at most one walk for each `now / 600`, and none where the
/// page is not to be playful.
pub fn walk_due(now: u64, since_open: u64) -> Option<Walker> {
    if since_open < FIRST_WALK_AFTER_SECONDS {
        return None;
    }
    Some(match now.div_euclid(SECTION_SECONDS).rem_euclid(3) {
        0 => Walker::Cat,
        1 => Walker::Astronaut,
        _ => Walker::Dino,
    })
}

/// Starts at most one walk in each section of ten minutes and forgets it once it is over, so
/// the hidden word comes back.
#[derive(Debug, Clone, Copy, Default)]
pub struct WalkClock {
    section: Option<u64>,
    walk: Option<Walk>,
}

impl WalkClock {
    /// Nobody sets out before `columns` are half filled: the figure would be unseen, and the
    /// section used up.
    pub fn tick(
        &mut self,
        now: u64,
        since_open: u64,
        at: Instant,
        columns: &[Option<Column>],
    ) -> Option<Walk> {
        self.walk = self
            .walk
            .filter(|walk| at.saturating_duration_since(walk.since) < WALK_AT_MOST);
        let section = now.div_euclid(SECTION_SECONDS);
        let filled = columns.iter().flatten().count();
        let half_filled = filled > 0 && filled * 2 >= columns.len();
        if self.walk.is_none() && self.section != Some(section) && half_filled {
            if let Some(who) = walk_due(now, since_open) {
                self.section = Some(section);
                self.walk = Some(Walk {
                    who,
                    since: at,
                    held: None,
                });
            }
        }
        self.walk
    }
}

/// Takes turns with the time of day, never by chance.
pub(in crate::head_data) fn cpu_word(now: u64) -> HiddenWord {
    let (glyphs, scale) = if now.div_euclid(SECTION_SECONDS).rem_euclid(2) == 0 {
        (vec![Glyph::N, Glyph::C, Glyph::R, Glyph::S], 3)
    } else {
        let glyphs = vec![
            Glyph::C,
            Glyph::O,
            Glyph::S,
            Glyph::M,
            Glyph::I,
            Glyph::C,
            Glyph::Space,
            Glyph::D,
            Glyph::R,
            Glyph::I,
            Glyph::F,
            Glyph::T,
        ];
        (glyphs, 2)
    };
    HiddenWord {
        short: (glyphs.len() > SHORT_WORD.len()).then(|| SHORT_WORD.to_vec()),
        glyphs,
        scale,
        at: 0.69,
        foot: 0.24,
    }
}

pub(in crate::head_data) fn memory_word(pressure_raised: bool) -> HiddenWord {
    let glyphs = if pressure_raised {
        vec![Glyph::Worried]
    } else {
        vec![
            Glyph::Smile,
            Glyph::Space,
            Glyph::N,
            Glyph::C,
            Glyph::R,
            Glyph::S,
        ]
    };
    HiddenWord {
        short: None,
        glyphs,
        scale: 1,
        at: 0.7,
        foot: 0.2,
    }
}

pub(in crate::head_data) fn network_word() -> HiddenWord {
    HiddenWord {
        short: None,
        glyphs: vec![Glyph::Monster],
        scale: 1,
        at: 0.705,
        foot: 0.3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_walk_in_ten_minutes_and_the_word_comes_back_after_it() {
        let start = Instant::now();
        let later = |seconds| start + Duration::from_secs(seconds);
        let mut clock = WalkClock::default();
        let full = [Some(Column::default()); 4];
        assert!(clock.tick(1200, 10, start, &full).is_none(), "just opened");
        assert!(clock.tick(1250, 50, start, &full).is_some());
        assert_eq!(
            clock
                .tick(1280, 80, later(30), &full)
                .map(|walk| walk.since),
            Some(start)
        );
        assert!(clock.tick(1310, 110, later(60), &full).is_none(), "crossed");
        assert!(
            clock.tick(1500, 300, later(250), &full).is_none(),
            "same section"
        );
        assert!(
            clock.tick(1800, 600, later(550), &full).is_some(),
            "next section"
        );
    }

    #[test]
    fn an_emptier_graph_waits_and_keeps_its_section() {
        let at = Instant::now();
        let mut clock = WalkClock::default();
        let filled = Some(Column::default());
        assert!(clock.tick(1250, 50, at, &[]).is_none());
        assert!(clock
            .tick(1260, 60, at, &[None, None, None, filled])
            .is_none());
        assert!(clock
            .tick(1270, 70, at, &[None, None, filled, filled])
            .is_some());
    }
}
