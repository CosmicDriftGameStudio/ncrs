//! Hermes writes the text of a mail: the wish, the card, and the way back to
//! the send form. The model is the scripted one; nothing is sent from here.

mod common;

#[cfg(test)]
mod tests {
    use ncrs_ai::{AiError, LocalModelStatus};
    use ncrs_hermes_chat::{
        start_mail_draft, Action, ChipReply, Entry, MailCard, MailDraftFacts, Message, Part, Step,
    };
    use ncrs_i18n::Msg;

    use crate::common::{say, Talk};

    const WRITTEN: &str = "Guten Tag Herr Petersen,\n\nvielen Dank für das Angebot.\n\nViele Grüße";

    fn talk() -> Talk {
        Talk::in_dir(tempfile::tempdir().unwrap(), &["archive"], &["inbox"])
    }

    fn facts(has_text: bool) -> MailDraftFacts {
        MailDraftFacts {
            account: "firma".to_owned(),
            from: "Firma rechnungen@firma.example".to_owned(),
            to: "Kunde Petersen <einkauf@petersen-technik.example>".to_owned(),
            subject: "Re: Angebot Wartungsvertrag".to_owned(),
            replied_text: Some("Bitte bestätigen Sie uns den Starttermin.".to_owned()),
            attachment_names: vec!["Auftragsbestätigung.pdf".to_owned()],
            has_text,
        }
    }

    fn started(has_text: bool) -> Talk {
        let mut talk = talk();
        let _task = start_mail_draft(&mut talk.state, facts(has_text), &talk.ctx);
        talk
    }

    fn written_card(talk: &Talk) -> MailCard {
        talk.last_parts()
            .iter()
            .find_map(|part| match part {
                Part::MailDraft(card) => Some(card.clone()),
                _ => None,
            })
            .expect("the card with the text")
    }

    fn only_form_action(talk: &Talk) -> Option<String> {
        match talk.actions.as_slice() {
            [Action::OpenCompose { text }] => text.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_chat_is_named_for_the_person_and_asks_for_the_wish() {
        let talk = started(false);
        assert_eq!(
            talk.state.chats.title_of_shown(),
            Some("Antwort an Kunde Petersen")
        );
        assert_eq!(talk.state.step, Step::MailWish);
        assert_eq!(
            talk.last_texts(),
            vec![say(Msg::HermesChatMailAskReply, &[])]
        );
        assert_eq!(
            talk.state
                .chips()
                .iter()
                .map(|chip| chip.reply.clone())
                .collect::<Vec<_>>(),
            vec![ChipReply::MailBackToForm]
        );
    }

    #[test]
    fn a_wish_becomes_a_card_and_the_button_hands_the_text_to_the_form() {
        let mut talk = started(false);
        talk.model.push_draft(Ok(WRITTEN));
        talk.type_text("danke sagen, Start am Montag");

        let asked = talk.model.drafted();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].wish, "danke sagen, Start am Montag");
        assert_eq!(
            asked[0].to,
            "Kunde Petersen <einkauf@petersen-technik.example>"
        );
        assert_eq!(
            asked[0].replied_text.as_deref(),
            Some("Bitte bestätigen Sie uns den Starttermin.")
        );
        assert_eq!(
            asked[0].attachment_names,
            vec!["Auftragsbestätigung.pdf".to_owned()]
        );

        let card = written_card(&talk);
        assert_eq!(card.text, WRITTEN);
        assert_eq!(
            card.title,
            say(
                Msg::HermesChatMailCardTitleReply,
                &[("subject", "Re: Angebot Wartungsvertrag")]
            )
        );
        assert_eq!(
            talk.last_texts(),
            vec![say(Msg::HermesChatMailCardIntroReply, &[])]
        );

        talk.press(&ChipReply::MailUseText);
        assert_eq!(only_form_action(&talk).as_deref(), Some(WRITTEN));
        assert_eq!(talk.state.step, Step::Idle);
    }

    #[test]
    fn text_in_the_form_is_only_replaced_after_a_question() {
        let mut talk = started(true);
        talk.model.push_draft(Ok(WRITTEN));
        talk.type_text("danke");
        talk.press(&ChipReply::MailUseText);

        assert!(talk.actions.is_empty());
        assert_eq!(
            talk.last_texts(),
            vec![say(Msg::HermesChatMailReplaceQuestion, &[])]
        );
        talk.press(&ChipReply::MailReplaceText);
        assert_eq!(only_form_action(&talk).as_deref(), Some(WRITTEN));
    }

    #[test]
    fn keeping_the_form_text_goes_back_without_a_text() {
        let mut talk = started(true);
        talk.model.push_draft(Ok(WRITTEN));
        talk.type_text("danke");
        talk.press(&ChipReply::MailUseText);
        talk.press(&ChipReply::MailBackToForm);
        assert_eq!(only_form_action(&talk), None);
    }

    #[test]
    fn a_missing_model_offers_the_download_later_and_the_form() {
        let mut talk = started(false);
        talk.model.set_status(LocalModelStatus::NotDownloaded);
        talk.type_text("danke");

        assert!(talk.model.drafted().is_empty());
        let replies: Vec<ChipReply> = talk
            .state
            .chips()
            .iter()
            .map(|chip| chip.reply.clone())
            .collect();
        assert_eq!(
            replies,
            vec![
                ChipReply::DownloadModel,
                ChipReply::Later,
                ChipReply::MailBackToForm
            ]
        );
        talk.press(&ChipReply::MailBackToForm);
        assert_eq!(only_form_action(&talk), None);
    }

    #[test]
    fn the_wish_goes_on_when_the_model_is_there() {
        let mut talk = started(false);
        talk.model.set_status(LocalModelStatus::NotDownloaded);
        talk.type_text("danke");
        assert!(talk.model.drafted().is_empty());

        talk.model.set_status(LocalModelStatus::Loaded {
            name: "test".to_owned(),
            memory_bytes: 0,
            compute: ncrs_ai::Compute::Cpu,
        });
        talk.model.push_draft(Ok(WRITTEN));
        talk.send(Message::ModelReady);
        assert_eq!(written_card(&talk).text, WRITTEN);
        assert_eq!(talk.model.drafted()[0].wish, "danke");
    }

    #[test]
    fn with_the_ai_off_hermes_offers_to_switch_it_on() {
        let mut talk = started(false);
        talk.ctx.ai_on = false;
        talk.type_text("danke");
        assert!(talk.model.drafted().is_empty());
        assert_eq!(talk.last_texts(), vec![say(Msg::HermesChatAiOff, &[])]);
        assert!(talk
            .state
            .chips()
            .iter()
            .any(|chip| chip.reply == ChipReply::TurnOnAi));
    }

    #[test]
    fn a_build_without_a_model_says_so_and_offers_the_form() {
        let mut talk = started(false);
        talk.ctx.model = None;
        talk.type_text("danke");
        assert_eq!(
            talk.last_texts(),
            vec![say(Msg::HermesChatMailNoModel, &[])]
        );
        talk.press(&ChipReply::MailBackToForm);
        assert_eq!(only_form_action(&talk), None);
    }

    #[test]
    fn a_failed_answer_keeps_the_way_back_to_the_form() {
        let mut talk = started(false);
        talk.model.push_draft(Err(AiError::TooLong));
        talk.type_text("danke");
        assert!(!talk.state.thread().iter().any(|entry| matches!(
            entry,
            Entry::Hermes { parts, .. } if parts.iter().any(|part| matches!(part, Part::MailDraft(_)))
        )));
        talk.press(&ChipReply::MailBackToForm);
        assert_eq!(only_form_action(&talk), None);
    }

    #[test]
    fn a_new_wish_asks_again_and_a_path_like_text_is_still_a_wish() {
        let mut talk = started(false);
        talk.model.push_draft(Ok("Erste Fassung."));
        talk.type_text("danke");
        talk.model.push_draft(Ok(WRITTEN));
        talk.type_text("/bitte kürzer");
        let asked = talk.model.drafted();
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[1].wish, "/bitte kürzer");
        assert_eq!(written_card(&talk).text, WRITTEN);
    }
}
