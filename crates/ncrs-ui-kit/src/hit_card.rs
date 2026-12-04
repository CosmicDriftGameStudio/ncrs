//! A hit of the search as three lines: icon, name, size and date; a dim line
//! under the name; chips and facts. The Hermes column at the right holds the
//! state of the file or mail and, for a file that came by mail, the envelope.

use iced::widget::text::{Span, Wrapping};
use iced::widget::{button, column, container, mouse_area, rich_text, row, span, text, Space};
use iced::{alignment, Color, Element, Length};
use ncrs_core::Selection;

use crate::file_icon::{file_icon, IconKind};
use crate::file_row::RowClick;
use crate::format;
use crate::hermes_kit::{self, ChipKind};
use crate::hermes_state::HermesFileState;
use crate::kit::{self, Icon};
use crate::layout::{HERMES_CELL_GAP, HERMES_COLUMN_WIDTH, TAG_COLUMN_WIDTH};
use crate::page_text::{ellipsis_line, CutAt};
use crate::palette::Palette;
use crate::theme::{self, font_size, size, spacing};
use crate::{APP_FONT, APP_FONT_BOLD};

const SIZE_COLUMN: f32 = 84.0;
const DATE_COLUMN: f32 = 150.0;
const ICON_SLOT: f32 = 28.0;
const ENVELOPE_GAP: f32 = 4.0;
const FACTS_LINE_HEIGHT_FACTOR: f32 = 1.3;
/// The symbol sits beside the name, the Hermes marks beside the second line.
const ICON_TOP: f32 = 8.0;
const MARKS_TOP: f32 = 24.0;

/// What the symbol in front of the name is.
#[derive(Debug, Clone, Copy)]
pub enum HitIcon {
    Mail,
    File(IconKind),
}

/// A piece of the third line after the chips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitSpan {
    Plain(String),
    /// What went right: "Anhang Eingeordnet".
    Good(String),
    /// The words that were searched for.
    Match(String),
}

pub struct HitCard<'a, M> {
    /// The tag button, built by the caller because it needs its own message.
    pub prefix: Element<'a, M>,
    pub icon: HitIcon,
    pub name: String,
    pub size: String,
    pub changed: String,
    /// The line under the name; the caller draws it with [`hit_ink`].
    pub detail: Element<'a, M>,
    pub chips: Vec<String>,
    pub facts: Vec<HitSpan>,
    pub state: Option<HermesFileState>,
    /// The words of the Hermes mark's tooltip, in the user's language.
    pub state_tip: String,
    /// The file came by mail: the envelope, with this as its tooltip.
    pub came_by_mail: Option<String>,
    /// The column at the right end exists; a list without a Hermes mark leaves it out.
    pub hermes_column: bool,
    /// The mail is gone from the server: the whole row is dimmed.
    pub faded: bool,
    pub mark: Selection,
    pub height: f32,
}

impl<M> std::fmt::Debug for HitCard<'_, M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HitCard").finish_non_exhaustive()
    }
}

/// The colour of the dim text of a row: the text colour of the selection on the cursor row and
/// on a marked row.
pub fn hit_ink(mark: Selection, panel_active: bool, palette: &Palette) -> Color {
    if mark.cursor && panel_active {
        palette.cursor_text
    } else if mark.tagged && panel_active {
        palette.tagged_text
    } else {
        palette.dim_text
    }
}

/// The dim second line of a hit: where it is.
pub fn hit_detail_line<'a, M: 'a>(content: &str, ink: Color) -> Element<'a, M> {
    text(content.to_owned())
        .size(font_size::SMALL)
        .font(APP_FONT)
        .color(ink)
        .wrapping(Wrapping::None)
        .into()
}

/// A link in the dim second line of a hit.
pub fn hit_detail_link<'a, M: Clone + 'a>(
    label: &str,
    on_press: M,
    palette: &Palette,
) -> Element<'a, M> {
    button(
        text(label.to_owned())
            .size(font_size::SMALL)
            .font(APP_FONT)
            .color(palette.accent)
            .wrapping(Wrapping::None),
    )
    .padding(0)
    .on_press(on_press)
    .style(theme::named_link_button(palette))
    .into()
}

pub fn state_icon(state: HermesFileState) -> Icon {
    match state {
        HermesFileState::Unread => Icon::Clock,
        HermesFileState::Planned => Icon::CircleArrowRight,
        HermesFileState::Reading => Icon::Loader,
        HermesFileState::Filed => Icon::CircleCheck,
        HermesFileState::Inquiry => Icon::CircleHelp,
        HermesFileState::Error => Icon::TriangleAlert,
        HermesFileState::Excluded => Icon::Ban,
    }
}

fn facts_line<'a, M: 'a>(
    facts: Vec<HitSpan>,
    ink: Color,
    highlighted: bool,
    palette: &Palette,
) -> Element<'a, M> {
    let success = palette.success;
    let strong = palette.text;
    let line = iced::widget::responsive(move |bounds| {
        let spans: Vec<Span<'a, ()>> = spans_fitting(&facts, bounds.width, font_size::SMALL)
            .into_iter()
            .map(|part| match part {
                HitSpan::Plain(content) => span(content).color(ink),
                HitSpan::Good(content) => {
                    span(content).color(if highlighted { ink } else { success })
                }
                HitSpan::Match(content) => span(content)
                    .color(if highlighted { ink } else { strong })
                    .font(APP_FONT_BOLD)
                    .underline(true),
            })
            .collect();
        rich_text(spans)
            .size(font_size::SMALL)
            .font(APP_FONT)
            .wrapping(Wrapping::None)
            .into()
    });
    container(line)
        .width(Length::Fill)
        .height(font_size::SMALL * FACTS_LINE_HEIGHT_FACTOR)
        .into()
}

/// The spans cut after as many characters as fit `width_px`, with `…` where the rest is left out.
fn spans_fitting(facts: &[HitSpan], width_px: f32, size: f32) -> Vec<HitSpan> {
    let whole: String = facts
        .iter()
        .map(|(HitSpan::Plain(text) | HitSpan::Good(text) | HitSpan::Match(text))| text.as_str())
        .collect();
    let fitted = format::fit_end(&whole, width_px, size);
    if fitted == whole {
        return facts.to_vec();
    }
    let mut room = fitted.chars().count().saturating_sub(1);
    let mut cut = Vec::new();
    for part in facts {
        let (HitSpan::Plain(text) | HitSpan::Good(text) | HitSpan::Match(text)) = part;
        let kept: String = text.chars().take(room).collect();
        room -= kept.chars().count();
        let ended = room == 0;
        let shown = if ended { format!("{kept}…") } else { kept };
        cut.push(match part {
            HitSpan::Plain(_) => HitSpan::Plain(shown),
            HitSpan::Good(_) => HitSpan::Good(shown),
            HitSpan::Match(_) => HitSpan::Match(shown),
        });
        if ended {
            break;
        }
    }
    cut
}

pub fn hit_card<'a, M: Clone + 'a>(
    card: HitCard<'a, M>,
    panel_active: bool,
    palette: &Palette,
    on_click: impl Fn(RowClick) -> M,
) -> Element<'a, M> {
    let HitCard {
        prefix,
        icon,
        name,
        size: size_text,
        changed,
        detail,
        chips,
        facts,
        state,
        state_tip,
        came_by_mail,
        hermes_column,
        faded,
        mark,
        height,
    } = card;
    let highlighted = mark.cursor && panel_active;
    let ink = theme::row_text_color(palette, false, highlighted, mark.tagged, panel_active);
    let name_ink = if faded && !highlighted {
        palette.dim_text
    } else {
        ink
    };
    let on_tint = highlighted || (mark.tagged && panel_active);
    let quiet = hit_ink(mark, panel_active, palette);
    let symbol: Element<'a, M> = match icon {
        HitIcon::Mail => kit::icon(Icon::Mail, name_ink),
        HitIcon::File(kind) => file_icon(kind, name_ink, size::ICON),
    };
    let cell = |content: &str, color: Color| -> Element<'a, M> {
        text(content.to_owned())
            .size(font_size::FILE)
            .font(APP_FONT)
            .color(color)
            .wrapping(Wrapping::None)
            .into()
    };
    let first_line = row![
        container(ellipsis_line(
            name,
            font_size::FILE,
            APP_FONT,
            name_ink,
            CutAt::Middle,
        ))
        .width(Length::Fill)
        .clip(true),
        container(cell(&size_text, quiet))
            .width(SIZE_COLUMN)
            .align_x(alignment::Horizontal::Right),
        container(cell(&changed, quiet))
            .width(DATE_COLUMN)
            .align_x(alignment::Horizontal::Right),
    ]
    .spacing(size::COLUMN_GAP);
    let chip_row = chips.iter().fold(
        row![]
            .spacing(hermes_kit::GAP_XS)
            .align_y(alignment::Vertical::Center),
        |line, label| {
            line.push(if on_tint {
                hermes_kit::chip_on_row(label, ink)
            } else {
                hermes_kit::chip(label, ChipKind::Own, None, palette)
            })
        },
    );
    let has_third_line = !chips.is_empty() || !facts.is_empty();
    let mut lines = column![first_line, container(detail).width(Length::Fill).clip(true),]
        .spacing(spacing::XS)
        .width(Length::Fill);
    if has_third_line {
        let third_line = row![chip_row, facts_line(facts, quiet, on_tint, palette)]
            .spacing(spacing::M)
            .align_y(alignment::Vertical::Center);
        lines = lines.push(container(third_line).width(Length::Fill).clip(true));
    }

    let glyph_color = |wanted: Color| if on_tint { ink } else { wanted };
    let mut marks = row![]
        .spacing(ENVELOPE_GAP)
        .align_y(alignment::Vertical::Center);
    if let Some(shown) = state {
        let color = glyph_color(theme::hermes_state_color(palette, shown));
        marks = marks.push(kit::tooltip(
            kit::icon(state_icon(shown), color),
            state_tip,
            iced::widget::tooltip::Position::Top,
            palette,
        ));
    }
    if let Some(tip) = came_by_mail {
        marks = marks.push(kit::tooltip(
            kit::icon(Icon::Mail, glyph_color(palette.dim_text)),
            tip,
            iced::widget::tooltip::Position::Top,
            palette,
        ));
    }
    let mut content = row![
        prefix,
        container(symbol)
            .width(ICON_SLOT)
            .height(Length::Fill)
            .padding(iced::Padding::ZERO.top(ICON_TOP))
            .align_x(alignment::Horizontal::Center),
        lines,
    ]
    .align_y(alignment::Vertical::Center);
    if hermes_column {
        content = content.push(
            container(marks)
                .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP).top(MARKS_TOP))
                .height(Length::Fill)
                .width(HERMES_COLUMN_WIDTH)
                .clip(true),
        );
    }
    let clicks = mouse_area(content.width(Length::Fill))
        .on_press(on_click(RowClick::Cursor))
        .on_double_click(on_click(RowClick::Open));
    let built = button(clicks)
        .padding([0.0, spacing::CELL_PADDING_X])
        .height(height - 1.0)
        .width(Length::Fill)
        .style(theme::row(palette, mark.tagged, mark.cursor, panel_active));
    column![built, theme::horizontal_rule(palette.border_inactive)].into()
}

/// The titles over the hits, in the columns of [`hit_card`].
pub fn hit_card_titles<'a, M: 'a>(
    name: &str,
    size_title: &str,
    changed: &str,
    hermes: Option<&str>,
    palette: &Palette,
) -> Element<'a, M> {
    let title = |content: &str| -> Element<'a, M> {
        text(content.to_owned())
            .size(font_size::SMALL)
            .color(palette.dim_text)
            .wrapping(Wrapping::None)
            .into()
    };
    let mut titles = row![
        Space::new().width(TAG_COLUMN_WIDTH + ICON_SLOT),
        container(title(name)).width(Length::Fill).clip(true),
        container(title(size_title))
            .width(SIZE_COLUMN)
            .align_x(alignment::Horizontal::Right),
        container(title(changed))
            .width(DATE_COLUMN)
            .align_x(alignment::Horizontal::Right),
    ]
    .spacing(size::COLUMN_GAP)
    .align_y(alignment::Vertical::Center);
    if let Some(title_text) = hermes {
        titles = titles.push(
            container(title(title_text))
                .padding(iced::Padding::ZERO.left(HERMES_CELL_GAP))
                .width(HERMES_COLUMN_WIDTH),
        );
    }
    container(titles)
        .padding([0.0, spacing::CELL_PADDING_X])
        .height(size::COLUMN_HEADER)
        .width(Length::Fill)
        .into()
}
