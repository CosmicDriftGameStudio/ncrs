use super::*;
use crate::message::StoreButton;
use ncrs_store::{Entitlement, FullKind};

pub fn full_version_groups<'a>(view: &SettingsView<'a>) -> Vec<Group<'a>> {
    let lang = view.lang;
    let entitlement = view.entitlement;
    let button_row = |label: Msg, button: StoreButton, caption: Msg, tone: Tone| {
        let message = SettingsMessage::Store(button);
        let button_caption = match (button, view.full_price) {
            (StoreButton::Buy, Some(price)) => {
                fill_template(lang.text(Msg::StoreButtonBuyPrice), &[("{price}", price)])
            }
            _ => lang.text(caption).to_owned(),
        };
        simple_row(
            label,
            None,
            ncrs_ui_kit::kit::button(&button_caption, Some(message.clone()), tone, view.palette),
            lang,
        )
        .keyed(RowKey::Press(message))
    };

    let mut rows = vec![simple_row(
        Msg::StoreRowStatus,
        None,
        wrapped_value_text(
            status_sentence(entitlement, lang),
            font_size::BODY,
            view.palette.text,
        ),
        lang,
    )];
    if entitlement == Entitlement::TrialNotStarted {
        rows.push(button_row(
            Msg::StoreRowTrial,
            StoreButton::StartTrial,
            Msg::StoreButtonStartTrial,
            Tone::Primary,
        ));
    }
    if !matches!(entitlement, Entitlement::Full(_)) {
        rows.push(button_row(
            Msg::StoreRowBuy,
            StoreButton::Buy,
            Msg::StoreButtonBuy,
            if entitlement == Entitlement::TrialNotStarted {
                Tone::Secondary
            } else {
                Tone::Primary
            },
        ));
    }
    if !matches!(entitlement, Entitlement::Full(_)) {
        rows.push(button_row(
            Msg::StoreRowRestore,
            StoreButton::Restore,
            Msg::StoreButtonRestore,
            Tone::Secondary,
        ));
    }
    vec![Group {
        intro: (!matches!(entitlement, Entitlement::Full(_)))
            .then(|| lang.text(Msg::StoreModelNote).to_owned()),
        title: String::new(),
        rows,
    }]
}

/// Where the trial or the purchase stands, in a sentence.
fn status_sentence(entitlement: Entitlement, lang: Language) -> String {
    match entitlement {
        Entitlement::Unrestricted | Entitlement::TrialNotStarted => {
            lang.text(Msg::StoreStatusNotStarted).to_owned()
        }
        Entitlement::Trial { days_left: 1 } => lang.text(Msg::StoreStatusTrialOne).to_owned(),
        Entitlement::Trial { days_left } => fill_template(
            lang.text(Msg::StoreStatusTrial),
            &[("{days}", &days_left.to_string())],
        ),
        Entitlement::Expired => lang.text(Msg::StoreStatusExpired).to_owned(),
        Entitlement::Full(FullKind::Purchased) => lang.text(Msg::StoreStatusBought).to_owned(),
        Entitlement::Full(FullKind::EarlierPurchase) => {
            lang.text(Msg::StoreStatusEarlier).to_owned()
        }
    }
}
