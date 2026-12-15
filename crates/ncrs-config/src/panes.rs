//! The `[panes]` section: how large the panes the user dragged are, one
//! entry for each pane of every tab.

use std::collections::BTreeMap;

/// A pane that can be dragged, by the key it has in `[panes]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PaneKey {
    GitSidebar,
    GitDetail,
    NotesSidebar,
    NotesPreview,
}

impl PaneKey {
    pub const ALL: [Self; 4] = [
        Self::GitSidebar,
        Self::GitDetail,
        Self::NotesSidebar,
        Self::NotesPreview,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::GitSidebar => "git_sidebar",
            Self::GitDetail => "git_detail",
            Self::NotesSidebar => "notes_sidebar",
            Self::NotesPreview => "notes_preview",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|pane| pane.key() == key)
    }
}

/// The sizes in logical pixels the user dragged panes to; a pane without an
/// entry has its standard size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaneSizes(BTreeMap<PaneKey, u16>);

impl PaneSizes {
    pub fn get(&self, pane: PaneKey) -> Option<u16> {
        self.0.get(&pane).copied()
    }

    /// These sizes with `pane` set, or dropped for `None`.
    pub fn with(&self, pane: PaneKey, size: Option<u16>) -> Self {
        let mut sizes = self.0.clone();
        match size {
            Some(pixels) => sizes.insert(pane, pixels),
            None => sizes.remove(&pane),
        };
        Self(sizes)
    }

    /// What `[panes]` holds, checked: a key that is no pane and a size that
    /// is no pixel count are dropped.
    pub fn from_entries<'a>(entries: impl IntoIterator<Item = (&'a str, i64)>) -> Self {
        Self(
            entries
                .into_iter()
                .filter_map(|(key, written)| {
                    let pane = PaneKey::parse(key)?;
                    let size = u16::try_from(written).ok().filter(|size| *size > 0)?;
                    Some((pane, size))
                })
                .collect(),
        )
    }
}
