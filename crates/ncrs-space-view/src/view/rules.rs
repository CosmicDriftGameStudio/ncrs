//! The page that says what counts as safe, how things are deleted and what is never touched.

use iced::widget::{column, container, row, Space};
use iced::{alignment, Element, Length, Padding};
use ncrs_i18n::{fill_template, Msg};
use ncrs_space::{catalog_msgs, CatalogId, Group};
use ncrs_ui_kit::color_chip::color_chip;
use ncrs_ui_kit::info_card::{
    card_note, card_text, check_line, dot_line, info_card, key_row, text_with_note,
};
use ncrs_ui_kit::kit::{self, Tone};
use ncrs_ui_kit::page_scroll::page_scroll_padded;
use ncrs_ui_kit::page_text::{page_heading, page_line};
use ncrs_ui_kit::theme::{self, font_size, spacing};

use super::list::group_color;
use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::shortcuts::Shortcut;

const RULES_SCROLL_ID: &str = "space-rules";

fn catalog_name(id: CatalogId, ctx: ViewCtx<'_>) -> String {
    fill_template(ctx.lang.text(catalog_msgs(id).0), &[("{name}", "")])
        .trim()
        .to_owned()
}

/// The running text of a line, with a dim hint flowing on behind it.
fn noted<'a>(name: String, hint: Option<String>, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    match hint {
        Some(words) => text_with_note(name, words, ctx.palette),
        None => card_text(name, ctx.palette),
    }
}

fn entry<'a>(name: String, hint_msg: Option<Msg>, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hint = hint_msg.map(|msg| ctx.lang.text(msg).to_owned());
    dot_line(noted(name, hint, ctx), ctx.palette)
}

/// A passed check with its dim hint behind it.
fn check_entry<'a>(name: Msg, hint_msg: Option<Msg>, ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let hint = hint_msg.map(|msg| ctx.lang.text(msg).to_owned());
    check_line(
        noted(ctx.lang.text(name).to_owned(), hint, ctx),
        ctx.palette,
    )
}

fn os_block<'a>(
    os: Msg,
    entries: Vec<Element<'a, Message>>,
    ctx: ViewCtx<'a>,
) -> Element<'a, Message> {
    column![
        page_line(
            ctx.lang.text(os).to_uppercase(),
            font_size::SMALL,
            ctx.palette.dim_text
        ),
        column(entries).spacing(spacing::XS),
    ]
    .spacing(spacing::XS)
    .into()
}

fn safe_card<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let everywhere = vec![
        entry(
            ctx.lang.text(Msg::SpaceRulesTargetFolders).to_owned(),
            Some(Msg::SpaceRulesHintCargoToml),
            ctx,
        ),
        entry(
            ctx.lang.text(Msg::SpaceRulesPackageTools).to_owned(),
            Some(Msg::SpaceRulesHintPackageCaches),
            ctx,
        ),
    ];
    let known = ctx.lang.text(Msg::SpaceRulesKnownFolder);
    let mac = vec![
        entry(
            format!("~/Library/Caches/{known}"),
            Some(Msg::SpaceRulesHintKnownTools),
            ctx,
        ),
        entry(
            "~/Library/Developer/Xcode/DerivedData".to_owned(),
            None,
            ctx,
        ),
        entry(
            "CoreSimulator".to_owned(),
            Some(Msg::SpaceRulesHintUnavailableSimulators),
            ctx,
        ),
        dot_line(
            noted(
                catalog_name(CatalogId::Homebrew, ctx),
                Some("~/Library/Caches/Homebrew".to_owned()),
                ctx,
            ),
            palette,
        ),
    ];
    let linux = vec![
        entry(
            format!("~/.cache/{known}"),
            Some(Msg::SpaceRulesHintKnownTools),
            ctx,
        ),
        entry("~/.cargo/registry/cache".to_owned(), None, ctx),
    ];
    let windows = vec![
        entry(format!("%LOCALAPPDATA%\\{known}\\Cache"), None, ctx),
        entry("%TEMP%".to_owned(), Some(Msg::SpaceRulesHintOlderWeek), ctx),
    ];
    let mut systems = vec![
        (Msg::SpaceRulesOsMacos, mac),
        (Msg::SpaceRulesOsLinux, linux),
        (Msg::SpaceRulesOsWindows, windows),
    ];
    let own = if cfg!(target_os = "macos") {
        0
    } else if cfg!(target_os = "windows") {
        2
    } else {
        1
    };
    if let Some(head) = systems.get_mut(..=own) {
        head.rotate_right(1);
    }
    let mut lines = vec![card_text(ctx.lang.text(Msg::SpaceRulesSafeText), palette)];
    lines.extend(
        systems
            .into_iter()
            .map(|(title, entries)| os_block(title, entries, ctx)),
    );
    lines.extend([
        os_block(Msg::SpaceRulesOsAll, everywhere, ctx),
        theme::horizontal_rule(palette.border_inactive),
        card_note(ctx.lang.text(Msg::SpaceRulesExactPaths), palette),
    ]);
    info_card(
        ctx.lang.text(Msg::SpaceRulesSafeHead),
        Some(group_color(Group::Safe, palette)),
        lines,
        palette,
    )
}

fn checks_card<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let check = |what: Msg, hint: Option<Msg>| check_entry(what, hint, ctx);
    let lines = vec![
        card_text(ctx.lang.text(Msg::SpaceRulesChecksText), palette),
        check(Msg::SpaceRulesCheckTool, Some(Msg::SpaceRulesCheckToolHint)),
        check(Msg::SpaceRulesCheckOpen, Some(Msg::SpaceRulesCheckOpenHint)),
        check(Msg::SpaceRulesCheckSymlink, None),
        check(
            Msg::SpaceRulesCheckUnchanged,
            Some(Msg::SpaceRulesCheckUnchangedHint),
        ),
        check(
            Msg::SpaceRulesCheckWorktree,
            Some(Msg::SpaceRulesCheckWorktreeHint),
        ),
    ];
    info_card(
        ctx.lang.text(Msg::SpaceRulesChecksHead),
        Some(group_color(Group::Worktrees, palette)),
        lines,
        palette,
    )
}

fn how_card<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    info_card(
        ctx.lang.text(Msg::SpaceRulesHowHead),
        Some(palette.accent),
        vec![
            card_text(ctx.lang.text(Msg::SpaceRulesHowSafe), palette),
            card_text(ctx.lang.text(Msg::SpaceRulesHowOwn), palette),
        ],
        palette,
    )
}

fn hermes_card<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    info_card(
        ctx.lang.text(Msg::SpaceRulesHermesHead),
        Some(palette.error),
        vec![
            card_text(ctx.lang.text(Msg::SpaceRulesHermesText), palette),
            dot_line(
                card_text(ctx.lang.text(Msg::SpaceRulesHermesSees), palette),
                palette,
            ),
            dot_line(
                card_text(ctx.lang.text(Msg::SpaceRulesHermesCannot), palette),
                palette,
            ),
        ],
        palette,
    )
}

fn never_card<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    info_card(
        ctx.lang.text(Msg::SpaceRulesNeverHead),
        Some(group_color(Group::Decide, palette)),
        vec![
            dot_line(
                card_text(ctx.lang.text(Msg::SpaceRulesNeverOwn), palette),
                palette,
            ),
            dot_line(
                card_text(ctx.lang.text(Msg::SpaceRulesNeverProtected), palette),
                palette,
            ),
            card_note(ctx.lang.text(Msg::SpaceRulesNeverDecide), palette),
        ],
        palette,
    )
}

fn keys_card<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let mut lines = vec![
        card_text(ctx.lang.text(Msg::SpaceRulesKeysText), palette),
        key_row(
            &ctx.keys.label(Shortcut::DeleteSafe),
            ctx.lang.text(Msg::SpaceRulesKeyDelete),
            palette,
        ),
        key_row(
            ctx.lang.text(Msg::SpaceKeyNameSpace),
            ctx.lang.text(Msg::SpaceRulesKeyEntry),
            palette,
        ),
        key_row(
            "\u{2190} \u{2192}",
            ctx.lang.text(Msg::SpaceRulesKeyFold),
            palette,
        ),
        key_row(
            "\u{21b5}",
            ctx.lang.text(Msg::SpaceRulesKeyDetails),
            palette,
        ),
        key_row(
            &ctx.keys.label(Shortcut::Rescan),
            ctx.lang.text(Msg::SpaceRulesKeyRescan),
            palette,
        ),
    ];
    if let Some(open_key) = ctx.open_key {
        lines.push(key_row(
            open_key,
            ctx.lang.text(Msg::SpaceRulesKeyEverywhere),
            palette,
        ));
    }
    lines.push(key_row(
        "F1",
        ctx.lang.text(Msg::SpaceRulesKeyCommands),
        palette,
    ));
    info_card(
        ctx.lang.text(Msg::SpaceRulesKeysHead),
        Some(palette.accent),
        lines,
        palette,
    )
}

/// The colours of the bars and what they stand for.
fn color_legend<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let chip = |msg: Msg, color| color_chip(ctx.lang.text(msg), color, None::<Message>);
    row![
        page_line(
            ctx.lang.text(Msg::SpaceRulesColors),
            font_size::SMALL,
            palette.dim_text
        ),
        chip(Msg::SpaceLegendSafe, group_color(Group::Safe, palette)),
        chip(
            Msg::SpaceLegendWorktrees,
            group_color(Group::Worktrees, palette)
        ),
        chip(Msg::SpaceLegendDecide, group_color(Group::Decide, palette)),
        chip(
            Msg::SpaceRulesColorBlocked,
            group_color(Group::InUse, palette)
        ),
    ]
    .spacing(spacing::M)
    .align_y(alignment::Vertical::Center)
    .into()
}

pub fn view<'a>(ctx: ViewCtx<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let head = row![
        column![
            page_heading(ctx.lang.text(Msg::SpaceRulesTitle), palette),
            page_line(
                ctx.lang.text(Msg::SpaceRulesSubtitle),
                font_size::SMALL,
                palette.dim_text
            ),
        ]
        .spacing(spacing::XS),
        Space::new().width(Length::Fill),
        kit::key_button(
            ctx.lang.text(Msg::SpaceKeyBack),
            ctx.lang.text(Msg::SpaceKeyNameEscape),
            Some(Message::HideRules),
            Tone::Secondary,
            palette,
        ),
    ]
    .align_y(alignment::Vertical::Center);
    let cards = row![
        column![safe_card(ctx)]
            .spacing(spacing::XL)
            .width(Length::FillPortion(1)),
        column![checks_card(ctx), how_card(ctx), hermes_card(ctx)]
            .spacing(spacing::XL)
            .width(Length::FillPortion(1)),
        column![never_card(ctx), keys_card(ctx)]
            .spacing(spacing::XL)
            .width(Length::FillPortion(1)),
    ]
    .spacing(spacing::XL);
    column![
        container(head).padding([spacing::L, spacing::XL]),
        theme::horizontal_rule(palette.border_inactive),
        container(color_legend(ctx)).padding([spacing::M, spacing::XL]),
        page_scroll_padded(
            RULES_SCROLL_ID,
            cards.into(),
            Padding::from([spacing::XL, spacing::XL])
        ),
    ]
    .height(Length::Fill)
    .into()
}
