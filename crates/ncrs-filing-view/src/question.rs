//! The question about one file that the rules of several targets match.

use std::path::PathBuf;

use iced::widget::column;
use iced::{Element, Length};
use ncrs_filing::sorting::RowPlace;
use ncrs_i18n::{Language, Msg};
use ncrs_index::TargetId;
use ncrs_ui_kit::confirm::focus_ring;
use ncrs_ui_kit::frame::{content_width, DialogSize, Frame, PageHint};
use ncrs_ui_kit::hermes_kit::{target_place_row, TargetPlace};
use ncrs_ui_kit::kit::{button, enter_button, scrim, Check, Tone};
use ncrs_ui_kit::page::keys::PageKey;
use ncrs_ui_kit::page::list_page::PageMessage;
use ncrs_ui_kit::theme::spacing;

use crate::ctx::ViewCtx;
use crate::message::Message;
use crate::run::file_name;
use crate::state::{place_of, Session};
use crate::texts::{count, say};

/// Under the buttons: beside them there is only room for Esc.
const KEYS: &[PageHint] = &[PageHint {
    key: "Tab",
    verb: Msg::DialogHintTabButton,
}];

/// Up to this many places the answer is one button per place.
const PLACES_AS_BUTTONS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// Below the source.
    pub relative: PathBuf,
    pub places: Vec<AskedPlace>,
    pub marked: usize,
    /// The button that has the keys, counted from the right.
    pub focus: usize,
}

/// What a button of the question answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Leave,
    /// The places of the question by their index.
    Places(Vec<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedPlace {
    place: (TargetId, PathBuf),
    /// The colour of the chip.
    index: usize,
    number: String,
    name: String,
    /// The rule and where the file would go.
    line: String,
    /// Only a longer list is ticked.
    ticked: bool,
}

impl Question {
    pub fn new(session: &Session, relative: PathBuf, places: &[RowPlace], lang: Language) -> Self {
        let asked_places = places
            .iter()
            .map(|place| {
                let index = session.target_index(&place.target).unwrap_or(usize::MAX);
                let line = say(
                    lang,
                    Msg::SortingQuestionOption,
                    &[
                        ("rule", session.rule_name(place.rule)),
                        ("path", &place.relative.display().to_string()),
                    ],
                );
                AskedPlace {
                    place: place_of(place),
                    index,
                    number: session.target_number(&place.target, lang),
                    name: session
                        .targets
                        .get(index)
                        .map_or_else(String::new, |target| target.name.clone()),
                    line,
                    ticked: false,
                }
            })
            .collect();
        Self {
            relative,
            places: asked_places,
            marked: 0,
            focus: 0,
        }
    }

    pub fn is_list(&self) -> bool {
        self.places.len() > PLACES_AS_BUTTONS
    }

    pub fn toggle(&mut self, at: usize) {
        if let Some(place) = self.places.get_mut(at) {
            place.ticked = !place.ticked;
        }
    }

    pub fn move_mark(&mut self, forward: bool) {
        let last = self.places.len().saturating_sub(1);
        self.marked = if forward {
            (self.marked + 1).min(last)
        } else {
            self.marked.saturating_sub(1)
        };
    }

    /// The buttons from left to right.
    pub fn choices(&self) -> Vec<Choice> {
        let all = 0..self.places.len();
        let mut choices = vec![Choice::Leave];
        if self.places.len() > 1 {
            choices.push(Choice::Places(all.clone().collect()));
        }
        if self.is_list() {
            let ticked = (0..).zip(&self.places).filter(|(_, place)| place.ticked);
            choices.push(Choice::Places(ticked.map(|(at, _)| at).collect()));
        } else {
            choices.extend(all.rev().map(|at| Choice::Places(vec![at])));
        }
        choices
    }

    /// What Enter answers.
    pub fn focused(&self) -> Option<Choice> {
        self.choices().into_iter().rev().nth(self.focus)
    }

    /// To the button beside, and from the last one round to the first.
    pub fn move_focus(&mut self, back: bool) {
        let count = self.choices().len();
        self.focus = (self.focus + if back { 1 } else { count - 1 }) % count;
    }

    pub fn places_at(&self, chosen: &[usize]) -> Vec<(TargetId, PathBuf)> {
        chosen
            .iter()
            .filter_map(|at| self.places.get(*at))
            .map(|asked| asked.place.clone())
            .collect()
    }
}

pub fn question_dialog<'a>(question: &'a Question, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let lang = ctx.lang;
    let mut frame = Frame::new(
        file_name(&question.relative),
        places(question, ctx),
        DialogSize::Wide,
        ctx.window,
        lang,
        ctx.palette,
    )
    .buttons(buttons(question, ctx))
    .on_close(Message::Page(PageMessage::Key(PageKey::Escape)))
    .escape_verb(Msg::SpaceKeyCancel)
    .under_keys(KEYS);
    match question.places.len() {
        0 | 1 => {}
        2 => frame = frame.subtitle(lang.text(Msg::SortingQuestionMatches)),
        many => frame = frame.subtitle(count(lang, Msg::FilingViewQuestionMatchesMany, many)),
    }
    scrim(frame.into_element())
}

fn places<'a>(question: &'a Question, ctx: ViewCtx<'_>) -> Element<'a, Message> {
    let width = content_width(DialogSize::Wide, ctx.window);
    let is_list = question.is_list();
    let lines = question.places.iter().enumerate().map(|(at, asked)| {
        let state = if asked.ticked { Check::On } else { Check::Off };
        target_place_row(
            TargetPlace {
                check: is_list.then_some((state, Message::QuestionToggle(at))),
                index: asked.index,
                label: &format!("{} {}", asked.number, asked.name),
                line: &asked.line,
                marked: is_list && question.marked == at,
            },
            width,
            ctx.palette,
        )
    });
    column(lines).spacing(spacing::M).width(Length::Fill).into()
}

fn buttons<'a>(question: &Question, ctx: ViewCtx<'_>) -> Vec<Element<'a, Message>> {
    let choices = question.choices();
    let count = choices.len();
    let shown = choices.into_iter().enumerate().map(|(at, choice)| {
        let label = choice_label(question, at, &choice, ctx.lang);
        let on_press = match choice {
            Choice::Leave => Some(Message::QuestionLeave),
            Choice::Places(chosen) if chosen.is_empty() => None,
            Choice::Places(chosen) => Some(Message::QuestionAnswer(chosen)),
        };
        let from_the_right = count - 1 - at;
        let has_focus = from_the_right == question.focus;
        let tone = if from_the_right == 0 {
            Tone::Primary
        } else {
            Tone::Secondary
        };
        let shown = if has_focus {
            enter_button(&label, on_press, tone, ctx.palette)
        } else {
            button(&label, on_press, tone, ctx.palette)
        };
        focus_ring(shown, has_focus, ctx.palette)
    });
    shown.collect()
}

fn choice_label(question: &Question, at: usize, choice: &Choice, lang: Language) -> String {
    let fixed = |msg: Msg| lang.text(msg).to_owned();
    match choice {
        Choice::Leave => fixed(Msg::SortingQuestionLeave),
        Choice::Places(_) if question.is_list() && at == 1 => fixed(Msg::FilingViewQuestionAll),
        Choice::Places(_) if question.is_list() => fixed(Msg::FilingViewQuestionFile),
        Choice::Places(chosen) => match chosen.as_slice() {
            [only] => question
                .places
                .get(*only)
                .map_or_else(String::new, |asked| {
                    say(lang, Msg::SortingQuestionOnly, &[("target", &asked.number)])
                }),
            _ => fixed(Msg::SortingQuestionBoth),
        },
    }
}
