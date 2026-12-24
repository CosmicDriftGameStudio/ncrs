//! What the monitor page looks at: how far back, which list, which row.

use std::collections::HashSet;

use crate::programs::ProgramKey;
use ncrs_i18n::Msg;

use crate::history::Window;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Span {
    #[default]
    TenMinutes,
    Hour,
    Day,
}

impl Span {
    pub const ALL: [Self; 3] = [Self::TenMinutes, Self::Hour, Self::Day];

    pub const fn seconds(self) -> u64 {
        match self {
            Self::TenMinutes => 600,
            Self::Hour => 3600,
            Self::Day => 86_400,
        }
    }

    pub const fn title(self) -> Msg {
        match self {
            Self::TenMinutes => Msg::MonitorSpanTenMinutes,
            Self::Hour => Msg::MonitorSpanHour,
            Self::Day => Msg::MonitorSpanDay,
        }
    }

    pub const fn closer(self) -> Self {
        match self {
            Self::TenMinutes | Self::Hour => Self::TenMinutes,
            Self::Day => Self::Hour,
        }
    }

    pub const fn wider(self) -> Self {
        match self {
            Self::TenMinutes => Self::Hour,
            Self::Hour | Self::Day => Self::Day,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListKind {
    #[default]
    Programs,
    Tree,
    Processes,
}

impl ListKind {
    pub const ALL: [Self; 3] = [Self::Programs, Self::Tree, Self::Processes];

    pub const fn title(self) -> Msg {
        match self {
            Self::Programs => Msg::MonitorKindPrograms,
            Self::Tree => Msg::MonitorKindTree,
            Self::Processes => Msg::MonitorKindProcesses,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Programs => Self::Tree,
            Self::Tree => Self::Processes,
            Self::Processes => Self::Programs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Cpu,
    Memory,
    Growth,
    Read,
    Written,
    Age,
    CpuTime,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKey {
    Program(ProgramKey),
    Process { pid: u32, start_time: u64 },
    More(ProgramKey),
}

/// What the page looks at. `at` is None while it follows the present.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Looking {
    pub span: Span,
    pub at: Option<u64>,
    pub kind: ListKind,
    pub sort: SortKey,
    /// Program whose tree shows all children.
    pub opened: HashSet<ProgramKey>,
    /// The groups of the tree that are open; `None` until it is decided which one starts open.
    pub unfolded: Option<HashSet<ProgramKey>>,
}

impl Looking {
    /// Whether the list is the tree of what runs now.
    pub fn is_tree(&self) -> bool {
        self.kind == ListKind::Tree && self.at.is_none()
    }

    /// Graphs: always ends at now, also looking back.
    pub fn window(&self, now: u64) -> Window {
        Window {
            from: now.saturating_sub(self.span.seconds()),
            to: now,
        }
    }

    /// Sums, growth, mini history: ends at `at`, else now.
    pub fn use_window(&self, now: u64) -> Window {
        self.window(self.at.unwrap_or(now))
    }

    pub fn shows_totals(&self) -> bool {
        self.kind == ListKind::Programs && self.at.is_none() && self.span != Span::TenMinutes
    }
}
