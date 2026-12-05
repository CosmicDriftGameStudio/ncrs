//! The font rows of the Appearance page: the family, the size and a preview
//! of a file panel in them.

use super::*;
use ncrs_config::panel_columns::{Appearance, FontChoice, FontSizeChoice, FONT_POINTS};
use ncrs_ui_kit::font;
use ncrs_ui_kit::hermes_kit::{field_dropdown, MenuItem};

const DROPDOWN_WIDTH: f32 = 300.0;

fn appearance_change(font: FontChoice, font_size: FontSizeChoice) -> Message {
    change(SettingChange::Appearance(Appearance { font, font_size }))
}

pub fn font_rows<'a>(view: &SettingsView<'a>) -> Vec<SettingRow<'a>> {
    let lang = view.lang;
    let palette = view.palette;
    let appearance = view.state.appearance();
    let system = view.state.system_font.as_ref();

    let family_choices = font_choices(view);
    let family_items: Vec<MenuItem<Message>> = family_choices
        .iter()
        .map(|(choice, label, hint)| {
            let mut item = MenuItem::new(
                label.clone(),
                appearance_change(choice.clone(), appearance.font_size),
            );
            item.key_hint = hint.clone();
            item
        })
        .collect();
    let family_selected = family_choices
        .iter()
        .position(|(choice, _, _)| *choice == appearance.font)
        .unwrap_or_default();

    let size_choices: Vec<FontSizeChoice> = std::iter::once(FontSizeChoice::System)
        .chain(FONT_POINTS.map(FontSizeChoice::Points))
        .collect();
    let size_items: Vec<MenuItem<Message>> = size_choices
        .iter()
        .map(|&choice| {
            let (template, points) = match choice {
                FontSizeChoice::System => (
                    Msg::SettingsFontSizeSystem,
                    format!("{:.0}", font::system_points(system)),
                ),
                FontSizeChoice::Points(points) => (Msg::SettingsFontSizePoints, points.to_string()),
            };
            MenuItem::new(
                fill_template(lang.text(template), &[("{size}", &points)]),
                appearance_change(appearance.font.clone(), choice),
            )
        })
        .collect();
    let size_selected = size_choices
        .iter()
        .position(|&choice| choice == appearance.font_size)
        .unwrap_or_default();

    let family_key = dropdown_key(&family_items, family_selected);
    let size_key = dropdown_key(&size_items, size_selected);
    vec![
        simple_row(
            Msg::SettingsRowFont,
            Some(Msg::SettingsRowFontNote),
            field_dropdown(DROPDOWN_WIDTH, &family_items, family_selected, palette),
            lang,
        )
        .keyed(family_key),
        simple_row(
            Msg::SettingsRowFontSize,
            Some(Msg::SettingsRowFontSizeNote),
            field_dropdown(DROPDOWN_WIDTH, &size_items, size_selected, palette),
            lang,
        )
        .keyed(size_key),
    ]
}

/// The entries of the font list: the system's font first, the font that ships
/// with the app (where it does) next, then every monospace family found.
fn font_choices(view: &SettingsView<'_>) -> Vec<(FontChoice, String, Option<String>)> {
    let lang = view.lang;
    let bundled = font::bundled_family();
    let system_family = font::system_family_name(view.state.system_font.as_ref());
    let mut choices = vec![(
        FontChoice::System,
        fill_template(
            lang.text(Msg::SettingsFontSystem),
            &[("{name}", &system_family)],
        ),
        None,
    )];
    if let Some(family) = bundled {
        choices.push((
            FontChoice::Named(family.to_owned()),
            family.to_owned(),
            Some(lang.text(Msg::SettingsFontBundled).to_owned()),
        ));
    }
    choices.extend(
        view.state
            .installed_fonts
            .iter()
            .filter(|family| Some(family.as_str()) != bundled && **family != system_family)
            .map(|family| (FontChoice::Named(family.clone()), family.clone(), None)),
    );
    choices
}
