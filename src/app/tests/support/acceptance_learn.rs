//! The Learn board: the rules Hermes learned from the mail of three accounts. The index is a real
//! one, the mails and the filed attachments are in it, `suggest_mail_rules` reads them with a
//! scripted model and the decisions are the ones the buttons make.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use chrono::{DateTime, Duration, TimeZone as _, Utc};
use ncrs_ai::{ChatModel, Levels, LocalModelStatus, ScriptedChatModel};
use ncrs_config::config::{Filing, MailSourceSetting, SourceSetting, TargetSetting};
use ncrs_filing::rules_work::{ListedRule, RulesLoad};
use ncrs_filing::sorting::test_support::{id, Setup};
use ncrs_filing::sorting::{
    adopt_mail_suggestions, suggest_mail_rules, MailSuggestion, MailSuggestions,
};
use ncrs_hermes_ui::rules_page::RulesPage;
use ncrs_hermes_ui::sorting_page::{SortingPage, SourceState};
use ncrs_index::{
    Condition, ConditionKind, ContentHash, DocumentFields, FieldOrigin, MailPlace, NewMail,
    RuleMail, RuleStage,
};
use ncrs_intake::{hash_path, LocationTransfer, MailSortSource, OnNoText, OnSeveralTargets};
use ncrs_intake::{SortSource, SortTarget};

use super::acceptance_a::{FIRMA, GMAIL, PRIVAT};

/// The filing pattern that fits a target: the invoices keep their folder, the others lie by year.
fn pattern_of(target: &str) -> &'static str {
    if target == "rechnungen" {
        "Rechnungen/{year}/{date}_{kind}"
    } else {
        "{year}/{date}_{kind}"
    }
}

const MAILS_READ: u32 = 5720;

/// One sender: who, where its filed mails lie, and how many of its mails do.
struct Sender {
    name: &'static str,
    account: &'static str,
    address: &'static str,
    target: &'static str,
    /// The folder the filed mails were moved to.
    folder: &'static str,
    matching: u32,
    total: u32,
    subject: &'static str,
    /// What the mails that do not fit are about.
    misfits: [&'static str; 2],
    /// The filed mails also lie in the inbox the sources read, so a dry run sees them there.
    in_inbox: bool,
}

const fn sender(
    name: &'static str,
    account: &'static str,
    address: &'static str,
    target: &'static str,
    folder: &'static str,
    matching: u32,
    total: u32,
) -> Sender {
    Sender {
        name,
        account,
        address,
        target,
        folder,
        matching,
        total,
        subject: "Ihre Rechnung",
        misfits: ["Ihre Rücksendung …", "Neue Anmeldung bei …"],
        in_inbox: false,
    }
}

/// The four that wait on the board, in the order of the board.
const FRESH: [Sender; 4] = [
    Sender {
        subject: "Ihre Bestellung 302-",
        ..sender(
            "Amazon.de Bestellungen",
            GMAIL,
            "bestellung@amazon.example",
            "rechnungen",
            "Belege",
            48,
            50,
        )
    },
    Sender {
        subject: "Terminbestätigung",
        misfits: ["Ihr Rezept liegt bereit", "Rechnung Laborleistung"],
        in_inbox: true,
        ..sender(
            "Praxis Dr. Albers",
            PRIVAT,
            "praxis@albers.example",
            "gesundheit",
            "Arzt",
            5,
            8,
        )
    },
    Sender {
        subject: "Nebenkostenabrechnung",
        ..sender(
            "Hausverwaltung Kühn",
            PRIVAT,
            "verwaltung@kuehn.example",
            "wohnung",
            "Posteingang",
            17,
            20,
        )
    },
    Sender {
        subject: "heise Newsletter",
        ..sender(
            "heise Newsletter",
            PRIVAT,
            "newsletter@heise.example",
            "zeitschriften",
            "Newsletter",
            61,
            64,
        )
    },
];

/// Taken rules (nine) and turned down ones (four), each with a few filed mails.
const DECIDED: [Sender; 13] = [
    sender(
        "Stadtwerke Nord",
        PRIVAT,
        "rechnung@stadtwerke.example",
        "rechnungen",
        "Rechnungen",
        4,
        4,
    ),
    sender(
        "Telekom",
        PRIVAT,
        "rechnung@telekom.example",
        "rechnungen",
        "Rechnungen",
        4,
        4,
    ),
    sender(
        "Vodafone",
        PRIVAT,
        "rechnung@vodafone.example",
        "rechnungen",
        "Rechnungen",
        4,
        4,
    ),
    sender(
        "GitHub [ncrs]",
        GMAIL,
        "billing@github.example",
        "rechnungen",
        "Rechnungen",
        4,
        4,
    ),
    sender(
        "Sparkasse",
        PRIVAT,
        "post@sparkasse.example",
        "kontoauszuege",
        "Rechnungen",
        4,
        4,
    ),
    sender(
        "Allianz",
        PRIVAT,
        "post@allianz.example",
        "versicherung",
        "Versicherung",
        4,
        4,
    ),
    sender(
        "HUK-Coburg",
        PRIVAT,
        "post@huk.example",
        "versicherung",
        "Versicherung",
        4,
        4,
    ),
    sender(
        "Finanzamt Hamburg",
        PRIVAT,
        "post@finanzamt.example",
        "steuer",
        "Steuer",
        4,
        4,
    ),
    sender(
        "Deutsche Bahn",
        GMAIL,
        "ticket@bahn.example",
        "reisen",
        "Reisen",
        4,
        4,
    ),
    sender(
        "Booking.com Buchungen",
        GMAIL,
        "mail@booking.example",
        "reisen",
        "Reisen",
        4,
        4,
    ),
    sender(
        "IKEA Rechnungen",
        PRIVAT,
        "rechnung@ikea.example",
        "rechnungen",
        "Rechnungen",
        4,
        4,
    ),
    sender(
        "ADAC Beiträge",
        PRIVAT,
        "post@adac.example",
        "versicherung",
        "Versicherung",
        4,
        4,
    ),
    sender(
        "Lohnabrechnung",
        FIRMA,
        "lohn@firma.example",
        "kontoauszuege",
        "Rechnungen",
        4,
        4,
    ),
];
const TAKEN_COUNT: usize = 9;
/// The taken rules in the order of `DECIDED`: `None` runs automatically, `Some(n)` waits for OKs
/// and has `n` of them in a row.
const TAKEN_STAGES: [(&str, Option<u32>); TAKEN_COUNT] = [
    ("Stadtwerke Nord", None),
    ("Telekom", None),
    ("Vodafone", Some(2)),
    ("GitHub [ncrs]", Some(2)),
    ("Sparkasse", None),
    ("Allianz", Some(2)),
    ("HUK-Coburg", Some(1)),
    ("Finanzamt Hamburg", Some(0)),
    ("Deutsche Bahn", Some(1)),
];

const TARGETS: [(&str, &str, &str); 8] = [
    ("rechnungen", "Rechnungen", "Documents/Rechnungen"),
    ("kontoauszuege", "Kontoauszüge", "Documents/Kontoauszüge"),
    ("versicherung", "Versicherung", "Documents/Versicherung"),
    ("steuer", "Steuer", "Documents/Steuer"),
    ("reisen", "Reisen", "Documents/Reisen"),
    ("gesundheit", "Gesundheit", "Documents/Gesundheit"),
    ("wohnung", "Wohnung", "Documents/Wohnung"),
    ("zeitschriften", "Zeitschriften", "Documents/Zeitschriften"),
];

/// What the board needs of the learning: the three lists and the rules page.
#[derive(Clone)]
pub(in crate::app) struct Learned {
    pub found: MailSuggestions,
    pub rules: Vec<(ncrs_index::Rule, RuleMail)>,
    /// The index the board was learned from, for the dry run of a rule the dialog proposes.
    pub access: ncrs_filing::sorting::SortingAccess,
    /// Keeps the folders of the targets on disk: the dry run reads the filed files there.
    pub _files: Arc<Setup>,
}

/// Where "now" of the learning is: the day the board says it started.
pub(in crate::app) fn learning_day() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 2, 9, 0, 0).unwrap()
}

fn day_of(spread: u32, at: u32, total: u32) -> DateTime<Utc> {
    days_before((spread * at).checked_div(total.max(1)).unwrap_or(0))
}

fn days_before(back: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 21, 8, 0, 0).unwrap() - Duration::days(i64::from(back))
}

struct Fill<'a> {
    setup: &'a Setup,
    /// The next mail number; a mail's hash and uid come from it.
    next: u32,
}

impl Fill<'_> {
    fn mail(
        &mut self,
        sender: &Sender,
        folder: &str,
        subject: &str,
        sent_at: DateTime<Utc>,
        attachment: Option<&ContentHash>,
    ) {
        self.next += 1;
        let number = self.next;
        let mut hash = [0; 32];
        for (slot, shift) in hash.iter_mut().zip([0, 8, 16, 24]) {
            *slot = u8::try_from((number >> shift) & 0xff).unwrap();
        }
        let also_inbox = sender.in_inbox && attachment.is_some() && folder != "Posteingang";
        let places = std::iter::once(folder).chain(also_inbox.then_some("Posteingang"));
        let mut inserted = None;
        for place in places {
            inserted = Some(self.setup.index_mut(|index| {
                index
                    .insert_mail(&NewMail {
                        hash: ContentHash(hash),
                        place: MailPlace {
                            account: sender.account.to_owned(),
                            folder: place.to_owned(),
                            uidvalidity: 7,
                            uid: number,
                        },
                        message_id: Some(format!("<{number}@example.org>")),
                        references: Vec::new(),
                        sender: format!("{} <{}>", sender.name, sender.address),
                        recipients: "me@example.org".to_owned(),
                        subject: subject.to_owned(),
                        sent_at: Some(sent_at),
                        flags: String::new(),
                        received_at: sent_at,
                        text: format!("{subject} {number}"),
                    })
                    .unwrap()
                    .id
            }));
        }
        let mail = inserted.expect("one place");
        // The word of the text condition stands in the text of the attachment: the rule reads it there.
        let attachment_text = if sender.in_inbox {
            format!("Rechnung\nTermin am {}", sent_at.format("%d.%m.%Y"))
        } else {
            "Invoice".to_owned()
        };
        if let Some(attached) = attachment {
            self.setup.index_mut(|index| {
                index
                    .link_attachment(mail, "1", "anhang.pdf", attached, 10, &attachment_text)
                    .unwrap();
            });
        }
    }

    /// The filed mails of `sender`, their attachments filed in its target, and the ones that do not
    /// fit.
    fn sender(&mut self, sender: &Sender, folder_of_target: &str) {
        // Two senders of one target must not file to the same name, so the kind is the first word.
        // A sender whose filed mails the dry run reads again files by the kind the text names.
        let kind: String = if sender.in_inbox {
            "Rechnung".to_owned()
        } else {
            sender
                .name
                .split(' ')
                .next()
                .unwrap_or_default()
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect()
        };
        let mut paths = Vec::new();
        let mut hashes = Vec::new();
        for at in 0..sender.matching {
            let sent = days_before(at);
            let layout = pattern_of(sender.target)
                .replace("{year}", &sent.format("%Y").to_string())
                .replace("{date}", &sent.format("%Y-%m-%d").to_string())
                .replace("{kind}", &kind);
            let relative = format!("{folder_of_target}/{layout}.txt");
            self.setup
                .write(&relative, &format!("{} Beleg {at}", sender.name));
            hashes.push(hash_path(&self.setup.path(&relative)).unwrap());
            paths.push((self.setup.path(&relative), sent.date_naive()));
        }
        self.setup
            .plan(&self.setup.source(folder_of_target, &[sender.target]));
        for (path, date) in &paths {
            let fields = DocumentFields {
                kind: Some(if sender.in_inbox {
                    "invoice".to_owned()
                } else {
                    kind.clone()
                }),
                date: Some(*date),
                ..DocumentFields::default()
            };
            self.setup.set_fields(path, &fields, FieldOrigin::Manual);
        }
        for (position, hash) in hashes.iter().enumerate() {
            let at = u32::try_from(position).unwrap();
            let subject = if sender.subject.ends_with('-') {
                format!("{}{}", sender.subject, 9000 - at * 7)
            } else {
                sender.subject.to_owned()
            };
            self.mail(sender, sender.folder, &subject, days_before(at), Some(hash));
        }
        for (at, subject) in (0..sender.total - sender.matching).zip(sender.misfits.iter().cycle())
        {
            self.mail(
                sender,
                "Posteingang",
                subject,
                day_of(50, 20 + at * 7, 50),
                None,
            );
        }
    }

    /// Mails of other senders, one each: they are read and say nothing.
    fn others(&mut self, count: u32) {
        let accounts = [PRIVAT, GMAIL, FIRMA];
        for at in 0..count {
            let other = Sender {
                account: accounts[usize::try_from(at % 3).unwrap()],
                address: "other@example.org",
                ..sender(
                    "Andere",
                    PRIVAT,
                    "other@example.org",
                    "rechnungen",
                    "Posteingang",
                    0,
                    1,
                )
            };
            let name = format!("Absender {at}");
            let sender = Sender {
                name: Box::leak(name.into_boxed_str()),
                ..other
            };
            self.mail(&sender, "Posteingang", "Hallo", day_of(50, at, count), None);
        }
    }
}

fn in_asking_order(mut senders: Vec<&Sender>) -> Vec<&Sender> {
    let accounts = [PRIVAT, GMAIL, FIRMA];
    senders.sort_by_key(|sender| {
        let rank = accounts
            .iter()
            .position(|account| *account == sender.account);
        (rank, sender.address)
    });
    senders
}

fn model() -> ScriptedChatModel {
    let model = ScriptedChatModel::new(LocalModelStatus::NotLoadedYet, []);
    // The learning asks for one pattern per sender, account by account, the senders by address:
    // first for all, then once more for the four that stay open.
    let all = in_asking_order(FRESH.iter().chain(DECIDED.iter()).collect());
    let open = in_asking_order(FRESH.iter().collect());
    for sender in all.into_iter().chain(open) {
        model.push_levels(Ok(Levels::from_pattern(pattern_of(sender.target)).unwrap()));
    }
    for _ in 0..40 {
        model.push_condition(Ok(Some("Termin".to_owned())));
    }
    model
}

fn mail_sources() -> Vec<MailSortSource> {
    [PRIVAT, GMAIL, FIRMA]
        .iter()
        .map(|account| MailSortSource {
            account: (*account).to_owned(),
            folder: "Posteingang".to_owned(),
            include: String::new(),
            exclude: String::new(),
            targets: TARGETS.iter().map(|target| id(target.0)).collect(),
            watch: true,
        })
        .collect()
}

fn build() -> Learned {
    let mut setup = Setup::new();
    setup.access.own.kind_language = ncrs_index::KindLanguage::German;
    // The two targets `Setup` makes are the first two of the board.
    for (name, _, _) in TARGETS.iter().skip(2) {
        setup.add_target(name, &name.to_uppercase(), Some(false));
    }
    let targets: Vec<(String, String)> = TARGETS
        .iter()
        .enumerate()
        .map(|(at, (name, _, _))| {
            let folder = match at {
                0 => "T1".to_owned(),
                1 => "T2".to_owned(),
                _ => name.to_uppercase(),
            };
            ((*name).to_owned(), folder)
        })
        .collect();
    let folder_of = |target: &str| {
        targets
            .iter()
            .find(|(name, _)| name == target)
            .map(|(_, folder)| folder.clone())
            .unwrap()
    };
    // `Setup` calls its two targets t1 and t2; the board's first two take their place.
    setup
        .access
        .targets
        .iter_mut()
        .take(2)
        .zip(TARGETS)
        .for_each(|(target, board)| {
            target.target.id = id(board.0);
            target.target.name = board.1.to_owned();
        });

    let mut fill = Fill {
        setup: &setup,
        next: 0,
    };
    for one in FRESH.iter().chain(DECIDED.iter()) {
        fill.sender(one, &folder_of(one.target));
    }
    let read = fill.next;
    fill.others(MAILS_READ - read);

    let model = model();
    let asked = Some(&model as &dyn ChatModel);
    let sources = mail_sources();
    let all =
        suggest_mail_rules(&setup.access, asked, &sources, &[], learning_day(), None).unwrap();
    let find = |from: &[MailSuggestion], name: &str| -> MailSuggestion {
        from.iter()
            .find(|one| one.sender_name == name)
            .unwrap_or_else(|| {
                let names: Vec<_> = from.iter().map(|one| one.sender_name.as_str()).collect();
                panic!(
                    "{name} is not suggested: {names:?}; read {} mails of {} accounts, {:?}",
                    all.mails_read, all.accounts, all.model
                )
            })
            .clone()
    };
    let taken: Vec<MailSuggestion> = DECIDED[..TAKEN_COUNT]
        .iter()
        .map(|one| find(&all.fresh, one.name))
        .collect();
    let dismissed: Vec<MailSuggestion> = DECIDED[TAKEN_COUNT..]
        .iter()
        .map(|one| find(&all.fresh, one.name))
        .collect();
    let made = adopt_mail_suggestions(&setup.access, &taken).unwrap();
    for MailSuggestion { key, name, .. } in &dismissed {
        let state = ncrs_index::MailSuggestionState::Dismissed;
        ncrs_filing::sorting::decide_mail_suggestion(&setup.access, key, name, state).unwrap();
    }
    // The stages are the ones the Aktivität board shows for the same rules.
    setup.index_mut(|index| {
        for (rule, (_, stage)) in made.iter().zip(TAKEN_STAGES) {
            match stage {
                Some(unchanged_oks) => {
                    for _ in 0..unchanged_oks {
                        index.count_unchanged_ok(*rule).unwrap();
                    }
                }
                None => index.set_rule_stage(*rule, RuleStage::Automatic).unwrap(),
            }
        }
    });

    let mut found =
        suggest_mail_rules(&setup.access, asked, &sources, &[], learning_day(), None).unwrap();
    // The index stamps a decision with the clock of the day it was made on: the board's days.
    // The board says the learning began on the 2nd of October.
    found.learned_since = chrono::NaiveDate::from_ymd_opt(2026, 10, 2);
    // The nine taken rules and the two Firma rules (Meyer Rechnungen, Mahnungen) of the Aktivität board.
    found.rules_existing = 11;
    // The board reads Amazon's mails by their text too; the learning asks for no word where 48 of 50 fit.
    for item in found
        .fresh
        .iter_mut()
        .filter(|item| item.sender_name == FRESH[0].name)
    {
        item.spec
            .conditions
            .list
            .push(Condition::new(ConditionKind::Substring, "Rechnung"));
    }
    for item in found
        .fresh
        .iter_mut()
        .filter(|item| item.sender_name == FRESH[1].name)
    {
        item.name = FRESH[1].name.to_owned();
        item.spec.name = Some(FRESH[1].name.to_owned());
    }
    // The rules that run automatically were taken first, on the day the Aktivität board says.
    for decided in &mut found.taken {
        let at = DECIDED
            .iter()
            .position(|one| one.name == decided.name)
            .expect("a decided sender");
        let day = if TAKEN_STAGES[at].1.is_none() {
            6
        } else {
            10 + u32::try_from(at).unwrap()
        };
        decided.decided_at = Utc.with_ymd_and_hms(2026, 11, day, 9, 0, 0).unwrap();
    }
    for decided in &mut found.dismissed {
        decided.decided_at = Utc.with_ymd_and_hms(2026, 11, 12, 9, 0, 0).unwrap();
    }
    // The index read them in the order of the clock of this run; the board's days decide, in the
    // order the index keeps (newest first, then account and sender).
    for decided in [&mut found.taken, &mut found.dismissed] {
        decided.sort_by(|left, right| {
            right
                .decided_at
                .cmp(&left.decided_at)
                .then_with(|| left.key.account.cmp(&right.key.account))
                .then_with(|| left.key.sender.cmp(&right.key.sender))
        });
    }
    let rules = setup.index(|index| {
        index
            .rules()
            .unwrap()
            .into_iter()
            .map(|rule| {
                let mail = index.rule_mail(rule.id).unwrap();
                (rule, mail)
            })
            .collect()
    });
    Learned {
        found,
        rules,
        access: setup.access.clone(),
        _files: Arc::new(setup),
    }
}

/// What the dropped task of the dialog would deliver: the real dry run of the form's rule over
/// the mails of the learned index.
pub(in crate::app) fn mail_tried(
    learned: &Learned,
    form: &mut ncrs_hermes_ui::rule_form::RuleForm,
) -> (u64, Result<ncrs_filing::sorting::MailTry, String>) {
    let generation = form.live_try.generation;
    let ncrs_hermes_ui::rule_form::FormTry { target, rule } =
        form.try_request(generation).expect("a valid form to try");
    let proposal = form.mail_proposal.clone().expect("a mail proposal");
    let result = ncrs_filing::sorting::try_mail_rule(
        &learned.access,
        &mail_sources(),
        &proposal.account,
        &target,
        &rule,
        &proposal.before,
    )
    .map_err(String::from);
    (generation, result)
}

pub(in crate::app) fn learned() -> Learned {
    static LEARNED: OnceLock<Learned> = OnceLock::new();
    LEARNED.get_or_init(build).clone()
}

fn home(below: &str) -> PathBuf {
    PathBuf::from("/Users/marc").join(below)
}

/// The filing settings the page behind the dialog shows: the board's targets and the three mailboxes.
pub(in crate::app) fn filing() -> Filing {
    Filing {
        enabled: true,
        targets: TARGETS
            .iter()
            .map(|(name, shown, below)| TargetSetting {
                target: SortTarget {
                    id: id(name),
                    name: (*shown).to_owned(),
                    path: home(below),
                    own_volume: Some(false),
                },
                paused: None,
            })
            .collect(),
        sources: vec![SourceSetting {
            source: SortSource {
                path: home("Downloads"),
                include: String::new(),
                exclude: String::new(),
                targets: vec![id("rechnungen")],
                watch: true,
                transfer: LocationTransfer::Move,
                no_text: OnNoText::Ask,
                several: OnSeveralTargets::Ask,
                own_volume: Some(false),
            },
            paused: None,
        }],
        mail_sources: mail_sources()
            .into_iter()
            .map(|source| MailSourceSetting {
                source,
                paused: None,
            })
            .collect(),
        ..Filing::default()
    }
}

pub(in crate::app) fn sorting_page(
    sources: usize,
    accounts: &[ncrs_config::config::MailAccount],
) -> SortingPage {
    SortingPage {
        states: vec![SourceState::Ready { questions: 0 }; sources],
        accounts: ncrs_hermes_ui::source_dialog::MailAccountChoice::of_all(accounts),
        facts: crate::app::settings_facts::source_facts(&super::acceptance_a_main::three_accounts()),
        ..SortingPage::default()
    }
}

/// The mails each taken rule filed, as the Aktivität board counts them.
const RULE_HITS: [(&str, u64); 9] = [
    ("Stadtwerke Nord", 48),
    ("Telekom", 12),
    ("Sparkasse", 21),
    ("Vodafone", 7),
    ("GitHub [ncrs]", 6),
    ("Allianz", 4),
    ("HUK-Coburg", 3),
    ("Deutsche Bahn", 4),
    ("Finanzamt Hamburg", 3),
];

pub(in crate::app) fn rules_page(learned: &Learned) -> RulesPage {
    let mut page = RulesPage::new();
    let listed = learned
        .rules
        .iter()
        .enumerate()
        .map(|(global_index, (rule, _))| ListedRule {
            rule: rule.clone(),
            global_index,
            hits: rule
                .spec
                .name
                .as_deref()
                .and_then(|name| RULE_HITS.iter().find(|(rule_name, _)| *rule_name == name))
                .map_or(0, |(_, hits)| *hits),
        })
        .collect();
    page.loaded(RulesLoad { rules: listed });
    page.set_mails(
        learned
            .rules
            .iter()
            .map(|(rule, mail)| (rule.id, mail.clone()))
            .collect(),
    );
    page
}
