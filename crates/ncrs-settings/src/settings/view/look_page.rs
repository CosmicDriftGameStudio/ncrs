//! The Appearance page: the scheme, the font and the tags up front, the colors
//! and the rarely used settings in two sections that fold.

use std::path::Path;

use iced::widget::{column, container, row};
use iced::{alignment, Color};

use super::font_rows::font_rows;
use super::preview::window_preview;
use super::*;
use crate::look::{LookEdit, LookSection};
use ncrs_config::palette::{contrast_ratio, parse_color, ColorRole, RoleOrigin, READABLE_CONTRAST};
use ncrs_ui_kit::color_picker::{
    color_picker, nearest_tone, segmented_dotted, swatch_button, tone_grid, ColorPicker,
    TONE_COLUMNS,
};
use ncrs_ui_kit::format::with_decimal_mark;
use ncrs_ui_kit::layout::SETTINGS_WIDE_CONTROL_WIDTH;
use ncrs_ui_kit::palette::hex;
use ncrs_ui_kit::setting_rows::RowLayout;
use ncrs_ui_kit::theme::{size, spacing};

const SURFACE_ROLES: [ColorRole; 7] = [
    ColorRole::Background,
    ColorRole::Panel,
    ColorRole::Bar,
    ColorRole::BarInactive,
    ColorRole::StatusBar,
    ColorRole::Dialog,
    ColorRole::Menu,
];
const TEXT_ROLES: [ColorRole; 4] = [
    ColorRole::Text,
    ColorRole::DimText,
    ColorRole::Directory,
    ColorRole::CursorText,
];
const MARK_ROLES: [ColorRole; 6] = [
    ColorRole::Cursor,
    ColorRole::Tagged,
    ColorRole::Border,
    ColorRole::Accent,
    ColorRole::Success,
    ColorRole::Error,
];

fn color_description(role: ColorRole) -> Msg {
    match role {
        ColorRole::Background => Msg::SettingsLookDescBackground,
        ColorRole::Panel => Msg::SettingsLookDescPanel,
        ColorRole::Text => Msg::SettingsLookDescText,
        ColorRole::DimText => Msg::SettingsLookDescDimText,
        ColorRole::Directory => Msg::SettingsLookDescDirectory,
        ColorRole::Cursor => Msg::SettingsLookDescCursor,
        ColorRole::CursorText => Msg::SettingsLookDescCursorText,
        ColorRole::Tagged => Msg::SettingsLookDescTagged,
        ColorRole::Border => Msg::SettingsLookDescBorder,
        ColorRole::Bar => Msg::SettingsLookDescBar,
        ColorRole::BarInactive => Msg::SettingsLookDescBarInactive,
        ColorRole::StatusBar => Msg::SettingsLookDescStatusBar,
        ColorRole::Dialog => Msg::SettingsLookDescDialog,
        ColorRole::Menu => Msg::SettingsLookDescMenu,
        ColorRole::Accent => Msg::SettingsLookDescAccent,
        ColorRole::Success => Msg::SettingsLookDescSuccess,
        ColorRole::Error => Msg::SettingsLookDescError,
    }
}

/// The color a text color is read on, for the roles that are read on one.
fn read_on(role: ColorRole) -> Option<ColorRole> {
    match role {
        ColorRole::Text
        | ColorRole::DimText
        | ColorRole::Directory
        | ColorRole::Tagged
        | ColorRole::Accent
        | ColorRole::Success
        | ColorRole::Error => Some(ColorRole::Panel),
        ColorRole::CursorText => Some(ColorRole::Cursor),
        _ => None,
    }
}

pub(in crate::settings::view) fn scheme_name(view: &SettingsView<'_>) -> String {
    view.lang.text(preset_label(view.preset)).to_owned()
}

fn theme_name(view: &SettingsView<'_>) -> Option<String> {
    let path = view.vscode_theme?;
    Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
}

/// The roles a VS Code theme in use has no color for.
pub fn missing_theme_roles(view: &SettingsView<'_>) -> Vec<ColorRole> {
    if view.vscode_theme.is_none() {
        return Vec::new();
    }
    view.state
        .config()
        .map(|config| {
            config
                .role_origins
                .missing_in_theme()
                .iter()
                .copied()
                .filter(|&role| config.role_origins.of(role) != RoleOrigin::Own)
                .collect()
        })
        .unwrap_or_default()
}

fn origin_of(role: ColorRole, view: &SettingsView<'_>) -> RoleOrigin {
    view.state
        .config()
        .map_or(RoleOrigin::Preset, |config| config.role_origins.of(role))
}

/// What "Back to" returns to for `role`: the theme when it has a color, else the scheme.
/// The row the search puts the keyboard on: the first color row it finds, a faulty one first.
pub fn first_hit_row(view: &SettingsView<'_>) -> Option<usize> {
    let query = query_of(view);
    if query.is_empty() || view.state.feature != SettingsFeature::Look {
        return None;
    }
    let whole = super::feature_name_matches(SettingsFeature::Look, &query, view.lang);
    let keyed: Vec<SettingRow<'_>> = super::groups_of(SettingsFeature::Look, view)
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|setting| whole || super::row_matches(setting, &query))
        .filter(|setting| setting.key.is_some())
        .collect();
    let is_color = |setting: &SettingRow<'_>| matches!(setting.key, Some(RowKey::Color { .. }));
    keyed
        .iter()
        .position(|setting| is_color(setting) && setting.problem.is_some())
        .or_else(|| keyed.iter().position(is_color))
}

/// The color role of the row the keyboard is on, or of the row above an open picker.
pub(in crate::settings::view) fn focused_color_role(view: &SettingsView<'_>) -> Option<ColorRole> {
    let query = view.state.query.trim().to_lowercase();
    let whole =
        query.is_empty() || super::feature_name_matches(SettingsFeature::Look, &query, view.lang);
    let keyed: Vec<SettingRow<'_>> = super::groups_of(SettingsFeature::Look, view)
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|setting| whole || super::row_matches(setting, &query))
        .filter(|setting| setting.key.is_some())
        .collect();
    let mut at = view.state.focus.row;
    loop {
        let setting = keyed.get(at)?;
        if let Some(role) = setting.search_key.as_deref().and_then(ColorRole::from_name) {
            return Some(role);
        }
        at = at.checked_sub(1)?;
    }
}

pub(in crate::settings::view) fn fallback_name(role: ColorRole, view: &SettingsView<'_>) -> String {
    let in_theme = !missing_theme_roles_all(view).contains(&role);
    match theme_name(view) {
        Some(theme) if in_theme => theme,
        _ => scheme_name(view),
    }
}

fn missing_theme_roles_all(view: &SettingsView<'_>) -> Vec<ColorRole> {
    match (view.vscode_theme, view.state.config()) {
        (Some(_), Some(config)) => config.role_origins.missing_in_theme().to_vec(),
        _ => Vec::new(),
    }
}

fn fallback_color(role: ColorRole, view: &SettingsView<'_>) -> Color {
    view.state
        .config()
        .and_then(|config| config.role_origins.base_color(role))
        .unwrap_or_else(|| view.preset.palette().color(role))
}

fn origin_text(role: ColorRole, view: &SettingsView<'_>) -> String {
    let lang = view.lang;
    match origin_of(role, view) {
        RoleOrigin::Own => lang.text(Msg::SettingsLookOriginOwn).to_owned(),
        RoleOrigin::VscodeTheme => fill_template(
            lang.text(Msg::SettingsLookOriginFrom),
            &[("{name}", &theme_name(view).unwrap_or_default())],
        ),
        RoleOrigin::Preset => match theme_name(view) {
            Some(theme) if missing_theme_roles_all(view).contains(&role) => fill_template(
                lang.text(Msg::SettingsLookOriginMissing),
                &[("{scheme}", &scheme_name(view)), ("{theme}", &theme)],
            ),
            _ => fill_template(
                lang.text(Msg::SettingsLookOriginFrom),
                &[("{name}", &scheme_name(view))],
            ),
        },
    }
}

/// The weakest pairing of every role that has a hard to read one, after the layers are resolved.
fn hard_to_read(view: &SettingsView<'_>) -> Vec<ncrs_core::palette::LowContrast> {
    let mut weakest: Vec<ncrs_core::palette::LowContrast> = Vec::new();
    for low in view.palette.low_contrasts() {
        match weakest
            .iter_mut()
            .find(|known| known.foreground == low.foreground)
        {
            Some(known) if low.ratio < known.ratio => *known = low,
            Some(_) => {}
            None => weakest.push(low),
        }
    }
    weakest
}

/// The contrast problem of a color row: its color against its weakest ground.
pub fn contrast_problem(role: ColorRole, view: &SettingsView<'_>) -> Option<String> {
    let warning = hard_to_read(view)
        .into_iter()
        .find(|low| low.foreground == role)?;
    let own = origin_of(role, view) == RoleOrigin::Own;
    Some({
        fill_template(
            view.lang.text(if own {
                Msg::SettingsContrastLow
            } else {
                Msg::SettingsContrastLowGiven
            }),
            &[
                (
                    "{background}",
                    view.lang.text(color_label(warning.background)),
                ),
                (
                    "{ratio}",
                    &with_decimal_mark(format!("{:.1}", warning.ratio), view.lang),
                ),
                ("{name}", &fallback_name(role, view)),
                ("{color}", &hex(fallback_color(role, view))),
            ],
        )
    })
}

fn query_of(view: &SettingsView<'_>) -> String {
    view.state.query.trim().to_lowercase()
}

fn role_matches(role: ColorRole, view: &SettingsView<'_>) -> bool {
    let query = query_of(view);
    !query.is_empty()
        && (contains_query(view.lang.text(color_label(role)), &query)
            || contains_query(role.name(), &query))
}

/// The color rows the search finds.
fn color_hits(view: &SettingsView<'_>) -> usize {
    ColorRole::ALL
        .iter()
        .filter(|&&role| role_matches(role, view))
        .count()
}

fn colors_open(view: &SettingsView<'_>) -> bool {
    let look = &view.state.look;
    if let Some(open) = look.colors_open {
        return open;
    }
    let config = view.state.config();
    ColorRole::ALL.iter().any(|&role| role_matches(role, view))
        || config.is_some_and(|loaded| {
            loaded.contrast_warning.is_some() || loaded.role_origins.count(RoleOrigin::Own) > 0
        })
}

fn advanced_open(view: &SettingsView<'_>) -> bool {
    view.state.look.advanced_open.unwrap_or_else(|| {
        view.state
            .config()
            .is_some_and(|config| config.vscode_warning.is_some())
    })
}

fn colors_summary(view: &SettingsView<'_>, open: bool) -> String {
    let lang = view.lang;
    let Some(config) = view.state.config() else {
        return String::new();
    };
    let origins = &config.role_origins;
    let counted = |msg: Msg, count: usize, name: &str| {
        fill_template(
            lang.text(msg),
            &[("{count}", &count.to_string()), ("{name}", name)],
        )
    };
    let mut parts = Vec::new();
    let own = origins.count(RoleOrigin::Own);
    if own > 0 {
        parts.push(counted(Msg::SettingsLookCountOwn, own, ""));
    }
    let from_theme = origins.count(RoleOrigin::VscodeTheme);
    if let (Some(theme), true) = (theme_name(view), from_theme > 0) {
        parts.push(counted(Msg::SettingsLookCountFrom, from_theme, &theme));
    }
    let from_scheme = origins.count(RoleOrigin::Preset);
    if from_scheme > 0 {
        parts.push(counted(
            Msg::SettingsLookCountFrom,
            from_scheme,
            &scheme_name(view),
        ));
    }
    let all_from_scheme = own == 0 && from_theme == 0 && hard_to_read(view).is_empty();
    let total = ColorRole::ALL.len().to_string();
    let counts = if all_from_scheme {
        fill_template(
            lang.text(Msg::SettingsLookCountAllScheme),
            &[("{count}", &total), ("{scheme}", &scheme_name(view))],
        )
    } else {
        let all = fill_template(lang.text(Msg::SettingsLookCountAll), &[("{count}", &total)]);
        format!("{all} \u{b7} {}", parts.join(" \u{b7} "))
    };
    if open {
        counts
    } else {
        format!(
            "{} \u{b7} {counts}",
            lang.text(Msg::SettingsLookColorsBlurb)
        )
    }
}

fn reset_source(view: &SettingsView<'_>) -> String {
    match theme_name(view) {
        Some(theme) => fill_template(
            view.lang.text(Msg::SettingsLookSourcePair),
            &[("{theme}", &theme), ("{scheme}", &scheme_name(view))],
        ),
        None => scheme_name(view),
    }
}

fn fold_hint(open: bool, view: &SettingsView<'_>) -> String {
    view.lang
        .text(if open {
            Msg::SettingsLookFoldClose
        } else {
            Msg::SettingsLookFoldOpen
        })
        .to_owned()
}

/// The bar of the colors stands in the search while one of its colors does.
fn bar_search_key(view: &SettingsView<'_>) -> Option<String> {
    ColorRole::ALL
        .iter()
        .any(|&role| role_matches(role, view))
        .then(|| query_of(view))
}

fn colors_head<'a>(view: &SettingsView<'a>, open: bool) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let own = view
        .state
        .config()
        .map_or(0, |config| config.role_origins.count(RoleOrigin::Own));
    let toggle = SettingsMessage::Look(LookEdit::Toggle(LookSection::Colors, !open));
    let mut buttons = Vec::new();
    if own > 0 {
        let label = if own == 1 {
            lang.text(Msg::SettingsLookResetOne).to_owned()
        } else {
            fill_template(
                lang.text(Msg::SettingsLookResetMany),
                &[("{count}", &own.to_string())],
            )
        };
        buttons.push(RowButton::new(
            label,
            Some(SettingsMessage::Look(LookEdit::AskReset)),
            Tone::Secondary,
        ));
    }
    let hard = hard_to_read(view).len();
    let mut rows = vec![SettingRow {
        search_key: bar_search_key(view),
        problem: (hard > 0).then(|| {
            fill_template(
                lang.text(Msg::SettingsLookCountHard),
                &[("{count}", &hard.to_string())],
            )
        }),
        ..SettingRow::section_bar(
            open,
            lang.text(Msg::SettingsLookSectionColors).to_owned(),
            colors_summary(view, open),
            fold_hint(open, view),
            toggle,
            buttons,
            view.palette,
        )
    }];
    if view.state.look.reset_asked {
        let asked = fill_template(
            lang.text(if own == 1 {
                Msg::SettingsLookResetAskOne
            } else {
                Msg::SettingsLookResetAsk
            }),
            &[
                ("{count}", &own.to_string()),
                ("{source}", &reset_source(view)),
            ],
        );
        let mut cancel = RowButton::new(
            lang.text(Msg::DialogCancel),
            Some(SettingsMessage::Look(LookEdit::CancelReset)),
            Tone::Secondary,
        );
        cancel.key = Some("Esc".to_owned());
        rows.push(SettingRow::adding_buttons(
            Some(asked),
            None,
            vec![
                cancel,
                RowButton::new(
                    lang.text(Msg::SettingsLookResetConfirm),
                    Some(SettingsMessage::Look(LookEdit::ConfirmReset)),
                    Tone::DangerOutline,
                ),
            ],
            view.palette,
        ));
    }
    if open {
        let layers = match theme_name(view) {
            Some(theme) => fill_template(
                lang.text(Msg::SettingsLookLayersTheme),
                &[("{theme}", &theme), ("{scheme}", &scheme_name(view))],
            ),
            None => fill_template(
                lang.text(Msg::SettingsLookLayersScheme),
                &[("{scheme}", &scheme_name(view))],
            ),
        };
        rows.push(SettingRow {
            search_key: bar_search_key(view),
            layout: RowLayout::Intro,
            list_indent: Some(0.0),
            ..SettingRow::text(
                String::new(),
                Some(layers),
                iced::widget::Space::new().into(),
            )
        });
    }
    rows
}

fn color_rows<'a>(role: ColorRole, view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let palette = view.palette;
    let field = SettingField::Color(role);
    let shown = palette.color(role);
    let contrast = contrast_problem(role, view);
    let own = origin_of(role, view) == RoleOrigin::Own;
    let back_to_base = change(SettingChange::Color { role, color: None });
    let enter_resets = own && contrast.is_some();
    let key = RowKey::Color {
        press: if enter_resets {
            back_to_base.clone()
        } else {
            SettingsMessage::Look(LookEdit::OpenPicker(role))
        },
        reset: own.then(|| back_to_base.clone()),
    };
    let mut control = row![status_text(origin_text(role, view), palette.dim_text)]
        .spacing(spacing::M)
        .align_y(alignment::Vertical::Center);
    if own {
        let back_label = fill_template(
            lang.text(Msg::SettingsLookBackTo),
            &[("{name}", &fallback_name(role, view))],
        );
        control = control.push(if contrast.is_some() {
            // The rescue must stay readable whatever the faulty palette is: it takes the built-in one.
            kit::key_button(
                &back_label,
                kit::ENTER_KEY,
                Some(back_to_base),
                Tone::Focused,
                &ThemePreset::Cosmic.palette(),
            )
        } else {
            kit::button(&back_label, Some(back_to_base), Tone::Secondary, palette)
        });
    }
    control = control
        .push(swatch_button(
            shown,
            SettingsMessage::Look(LookEdit::OpenPicker(role)),
            palette,
        ))
        .push(
            container(setting_field(
                field,
                role.field_id(),
                &hex(shown),
                true,
                view,
            ))
            .width(size::HEX_FIELD_WIDTH),
        );
    let query = query_of(view);
    let by_key_only = !query.is_empty()
        && contains_query(role.name(), &query)
        && !contains_query(lang.text(color_label(role)), &query);
    let color_row = SettingRow {
        key: Some(key),
        config_key: by_key_only.then(|| role.name().to_owned()),
        search_key: Some(role.name().to_owned()),
        problem: field_problem(field, view).or(contrast),
        in_command_list: true,
        ..SettingRow::line(
            lang.text(color_label(role)).to_owned(),
            lang.text(color_description(role)).to_owned(),
            control.into(),
        )
    };
    let mut rows = vec![color_row];
    if let Some(picker) = view
        .state
        .look
        .picker
        .as_ref()
        .filter(|open| open.role == role)
    {
        let chosen = parse_color(picker.draft.trim()).ok();
        let contrast_line = read_on(role).zip(chosen).map(|(ground, color)| {
            let ratio = contrast_ratio(color, palette.color(ground));
            let template = if ratio >= READABLE_CONTRAST {
                Msg::SettingsLookPickerGood
            } else {
                Msg::SettingsLookPickerBad
            };
            (
                fill_template(
                    lang.text(template),
                    &[
                        ("{background}", lang.text(color_label(ground))),
                        ("{ratio}", &with_decimal_mark(format!("{ratio:.1}"), lang)),
                    ],
                ),
                ratio >= READABLE_CONTRAST,
            )
        });
        let before_note = format!("{} {}", hex(shown), origin_text(role, view));
        let schemes = ThemePreset::ALL
            .iter()
            .map(|&preset| {
                (
                    lang.text(preset_label(preset)).to_owned(),
                    preset.palette().color(role),
                )
            })
            .collect();
        let picker_view = ColorPicker {
            before_title: lang.text(Msg::SettingsLookPickerBefore).to_owned(),
            before: shown,
            before_note,
            schemes_title: lang.text(Msg::SettingsLookPickerSchemes).to_owned(),
            schemes,
            tones_title: lang.text(Msg::SettingsLookPickerTones).to_owned(),
            new_title: lang.text(Msg::SettingsLookPickerNew).to_owned(),
            draft: picker.draft.clone(),
            chosen,
            active_tone: Some(nearest_tone(chosen.unwrap_or(shown))),
            contrast: contrast_line,
            config_name: fill_template(
                lang.text(Msg::SettingsLookPickerKey),
                &[("{key}", role.name())],
            ),
            cancel_label: lang.text(Msg::DialogCancel).to_owned(),
            apply_label: lang.text(Msg::SettingsLookPickerApply).to_owned(),
            on_tone: |text| SettingsMessage::Look(LookEdit::Draft(text)),
            on_draft: |text| SettingsMessage::Look(LookEdit::Draft(text)),
            on_cancel: SettingsMessage::Look(LookEdit::CancelPicker),
            on_apply: SettingsMessage::Look(LookEdit::ApplyPicker),
        };
        let tones = tone_grid()
            .into_iter()
            .flatten()
            .map(|tone| SettingsMessage::Look(LookEdit::Draft(hex(tone))))
            .collect();
        rows.push(SettingRow {
            layout: RowLayout::Bare,
            control_width: None,
            key: Some(RowKey::Tones {
                cells: tones,
                columns: TONE_COLUMNS,
                apply: SettingsMessage::Look(LookEdit::ApplyPicker),
                cancel: SettingsMessage::Look(LookEdit::CancelPicker),
            }),
            ..SettingRow::text(String::new(), None, color_picker(picker_view, palette))
        });
    }
    rows
}

fn color_group<'a>(title: Msg, roles: &[ColorRole], view: &SettingsView<'a>) -> Group<'a> {
    Group {
        intro: None,
        title: view.lang.text(title).to_owned(),
        rows: roles
            .iter()
            .flat_map(|&role| color_rows(role, view))
            .collect(),
    }
}

fn preset_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    let lang = view.lang;
    let options: Vec<(&str, Message, Option<Color>)> = ThemePreset::ALL
        .iter()
        .map(|&preset| {
            (
                lang.text(preset_label(preset)),
                change(SettingChange::Preset(preset)),
                Some(preset.palette().tagged),
            )
        })
        .collect();
    let chosen = ThemePreset::ALL
        .iter()
        .position(|&preset| preset == view.preset)
        .unwrap_or_default();
    let keys = choice_key(
        options
            .iter()
            .map(|(_, message, _)| message.clone())
            .collect(),
        chosen,
    );
    let mut row = simple_row(
        Msg::SettingsRowPreset,
        Some(Msg::SettingsRowPresetNote),
        segmented_dotted(&options, chosen, false, view.palette),
        lang,
    );
    row.marked_controls = vec![segmented_dotted(&options, chosen, true, view.palette)];
    row.control_width = Some(SETTINGS_WIDE_CONTROL_WIDTH);
    row.keyed_maybe(keys)
}

fn open_vsx_row<'a>(view: &SettingsView<'a>) -> SettingRow<'a> {
    simple_row(
        Msg::SettingsRowOpenVsx,
        Some(Msg::SettingsRowOpenVsxNote),
        kit::button(
            view.lang.text(Msg::SettingsVscodeFetch),
            Some(SettingsMessage::OpenThemeFetch),
            Tone::Secondary,
            view.palette,
        ),
        view.lang,
    )
    .keyed(RowKey::Press(SettingsMessage::OpenThemeFetch))
}

pub fn look_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let lang = view.lang;
    let mut front = vec![preset_row(view)];
    front.extend(font_rows(view));
    front.extend(file_tags_rows(view));
    let mut groups = vec![Group {
        intro: None,
        title: String::new(),
        rows: front,
    }];

    let open = colors_open(view);
    groups.push(Group {
        intro: None,
        title: String::new(),
        rows: colors_head(view, open),
    });
    if open {
        groups.push(color_group(
            Msg::SettingsLookGroupSurfaces,
            &SURFACE_ROLES,
            view,
        ));
        groups.push(color_group(Msg::SettingsLookGroupText, &TEXT_ROLES, view));
        groups.push(color_group(Msg::SettingsLookGroupMarks, &MARK_ROLES, view));
    }

    let advanced = advanced_open(view);
    let config_path = if cfg!(windows) {
        "%APPDATA%\\ncrs\\config.toml".to_owned()
    } else {
        shown_path(&view.home.join(".config/ncrs/config.toml"), view.home)
    };
    let loaded = match theme_name(view) {
        Some(theme) => fill_template(
            lang.text(Msg::SettingsLookThemeLoaded),
            &[("{theme}", &theme)],
        ),
        None => lang.text(Msg::SettingsLookThemeNone).to_owned(),
    };
    let mut advanced_rows = vec![SettingRow::section_bar(
        advanced,
        lang.text(Msg::SettingsLookSectionAdvanced).to_owned(),
        fill_template(
            lang.text(Msg::SettingsLookAdvancedSummary),
            &[("{path}", &config_path), ("{loaded}", &loaded)],
        ),
        fold_hint(advanced, view),
        SettingsMessage::Look(LookEdit::Toggle(LookSection::Advanced, !advanced)),
        Vec::new(),
        view.palette,
    )];
    if advanced {
        advanced_rows.push(vscode_row(view));
        advanced_rows.push(open_vsx_row(view));
    }
    groups.push(Group {
        intro: None,
        title: String::new(),
        rows: advanced_rows,
    });
    groups
}

/// The named rows of the page, which the search shows or hides.
fn named_rows<'a>(
    view: &SettingsView<'a>,
) -> impl Iterator<Item = ncrs_ui_kit::setting_rows::SettingRow<'a, Message>> + use<'a> {
    look_groups(view)
        .into_iter()
        .flat_map(|group| group.rows)
        .filter(|setting| {
            matches!(setting.layout, RowLayout::Form | RowLayout::SectionBar)
                && !setting.label.is_empty()
        })
}

/// What the search found on the page: color roles and named rows. The colors bar that shows only
/// because its colors match (its `search_key` is the query then) is not counted on top of them.
pub(in crate::settings::view) fn look_hits(view: &SettingsView<'_>, query: &str) -> usize {
    color_hits(view)
        + named_rows(view)
            .filter(|setting| setting.search_key.is_none() && row_matches(setting, query))
            .count()
}

/// The rows and sections the search hides, worded as a list.
fn hidden_names(view: &SettingsView<'_>, query: &str) -> String {
    let mut names: Vec<String> = named_rows(view)
        .filter(|setting| !row_matches(setting, query))
        .map(|setting| setting.label)
        .collect();
    match names.pop() {
        Some(last) if !names.is_empty() => fill_template(
            view.lang.text(Msg::SettingsLookHiddenJoin),
            &[("{list}", &names.join(", ")), ("{last}", &last)],
        ),
        Some(only) => only,
        None => String::new(),
    }
}

/// What stays at the top while the page scrolls: the heading, the preview of the window and,
/// under it, what the search found. The preview has fewer lines once the page is long.
pub fn look_pinned<'a>(view: &SettingsView<'a>) -> iced::Element<'a, Message> {
    let lang = view.lang;
    let palette = view.palette;
    let pinned = colors_open(view) || advanced_open(view);
    let note = lang.text(if pinned {
        Msg::SettingsLookPreviewPinned
    } else {
        Msg::SettingsRowFontPreviewNote
    });
    let mut top = column![
        heading(SettingsFeature::Look, view),
        row![
            kit::dim(
                lang.text(Msg::SettingsRowFontPreview).to_uppercase(),
                palette
            ),
            kit::dim(note.to_owned(), palette),
        ]
        .spacing(spacing::M),
        window_preview(view, pinned),
    ]
    .spacing(spacing::XS);
    let query = query_of(view);
    if !query.is_empty() {
        let hits = look_hits(view, &query);
        top = top.push(kit::dim(
            fill_template(
                lang.text(Msg::SettingsLookSearchHint),
                &[
                    ("{count}", &hits.to_string()),
                    ("{query}", view.state.query.trim()),
                    ("{hidden}", &hidden_names(view, &query)),
                ],
            ),
            palette,
        ));
    } else if pinned && view.state.look.front_rows_hidden {
        top = top.push(kit::dim(
            lang.text(Msg::SettingsLookPreviewScrolled).to_owned(),
            palette,
        ));
    }
    top.into()
}
