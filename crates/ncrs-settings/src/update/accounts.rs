//! The mailbox dialog and the removal of a mailbox. The password and the
//! sign-in go into the keychain when the mailbox is saved and leave it when it
//! is removed; the config only learns the account.

use std::sync::Arc;

use iced::widget::operation;
use iced::Task;
use ncrs_ai::Secret;
use ncrs_config::config::{derive_mail_account_id, MailAccount, MailKind};
use ncrs_i18n::{fill_template, Msg};
use ncrs_mail::{Detail, MailError, SecretKind};

use super::on_open;
use super::page::in_settings;
use crate::accounts::view::{PASSWORD_FIELD_ID, REPAIR_FIELD_ID};
use crate::accounts::{
    saved_accounts, AccountCard, AccountField, AccountsMessage, CheckJob, Login, OutlookJob,
    OutlookTokens, Phase, GOOGLE_APP_PASSWORDS_URL,
};
use crate::action::Action;
use crate::ctx::Ctx;
use crate::message::{Message, SettingChange, SettingsMessage};
use crate::question::Asking;
use crate::settings::{FolderLeave, SettingsState};
use crate::state::Settings;
use crate::write::write_setting;

pub fn update(
    settings: &mut Settings,
    message: AccountsMessage,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    match message {
        AccountsMessage::Add(kind) => {
            if let Some(state) = settings.page.as_mut() {
                state.account = Some(AccountCard::new(kind));
                state.add_menu_open = false;
            }
        }
        AccountsMessage::ToggleAddMenu => on_open(&mut settings.page, |state| {
            state.add_menu_open = !state.add_menu_open
        }),
        AccountsMessage::ToggleFolders => on_open(&mut settings.page, |state| {
            state.account_folders_open = !state.account_folders_open
        }),
        AccountsMessage::ToggleMore => on_open(&mut settings.page, |state| {
            state.account_more_open = !state.account_more_open
        }),
        AccountsMessage::Edit(id) => on_open(&mut settings.page, |state| {
            state.account = card_of(state, &id)
        }),
        AccountsMessage::Close => on_open(&mut settings.page, |state| state.close_dialog()),
        AccountsMessage::Typed(field, text) => {
            with_card(settings, |card| card.set_field(field, text))
        }
        AccountsMessage::Security(security) => with_card(settings, |card| card.security = security),
        AccountsMessage::SmtpSecurity(security) => {
            with_card(settings, |card| card.smtp_security = security)
        }
        AccountsMessage::Since(since) => with_card(settings, |card| card.since = since),
        AccountsMessage::ToggleFolder(index) => {
            with_card(settings, |card| {
                if let Some(folder) = card
                    .folders
                    .as_mut()
                    .and_then(|listed| listed.get_mut(index))
                {
                    folder.on = !folder.on;
                }
            });
        }
        AccountsMessage::ToggleAttachments => {
            with_card(settings, |card| {
                card.skip_attachments = !card.skip_attachments
            });
        }
        AccountsMessage::OpenGoogle => open_link(settings, GOOGLE_APP_PASSWORDS_URL, ctx),
        AccountsMessage::Check => return check(settings, ctx),
        AccountsMessage::Connect => {
            with_card(settings, |card| card.connect_after_check = card.can_check());
            return check(settings, ctx);
        }
        AccountsMessage::SignIn => return sign_in(settings, ctx),
        AccountsMessage::CancelWait => with_card(settings, AccountCard::cancel_wait),
        AccountsMessage::Checked { generation, result } => {
            let mut connect = false;
            with_card(settings, |card| {
                if card.generation != generation || card.phase != Phase::Checking {
                    return;
                }
                card.phase = Phase::Idle;
                match result {
                    Ok(listed) => {
                        card.list_folders(listed);
                        connect = std::mem::take(&mut card.connect_after_check);
                    }
                    Err(error) => {
                        card.connect_after_check = false;
                        card.error = Some(error);
                    }
                }
            });
            if connect {
                return save(settings, ctx);
            }
        }
        AccountsMessage::SignedIn { generation, result } => {
            return signed_in(settings, generation, result, ctx);
        }
        AccountsMessage::Save => return save(settings, ctx),
        AccountsMessage::AskRemove(id) => on_open(&mut settings.page, |state| {
            state.ask(Asking::RemoveAccount(id))
        }),
        AccountsMessage::CopyLink => {
            // For a computer without a browser at hand.
            if let Some(link) = card(settings).and_then(|card| card.link.get()) {
                return iced::clipboard::write(link);
            }
        }
        AccountsMessage::OpenAccount(id) => {
            if let Some(state) = settings.page.as_mut() {
                state.close_dialog();
                state.selected_account = Some(id);
            }
        }
        AccountsMessage::Select(id) => {
            on_open(&mut settings.page, |state| {
                state.selected_account = Some(id)
            });
            return operation::focus(REPAIR_FIELD_ID);
        }
        AccountsMessage::TogglePause(id) => return toggle_pause(settings, &id, ctx),
        AccountsMessage::OpenInPanel(id) => actions.push(Action::OpenMailInPanel(id)),
        AccountsMessage::AskFolders(id, folders) => return ask_folders(settings, id, folders, ctx),
        AccountsMessage::SetFolders(id, folders) => {
            return change_account(settings, &id, ctx, |account| account.folders = folders);
        }
        AccountsMessage::SetSince(id, since) => {
            return change_account(settings, &id, ctx, |account| account.since = since);
        }
        AccountsMessage::SetSkipAttachments(id, skip) => {
            return change_account(settings, &id, ctx, |account| {
                account.skip_attachments = skip
            });
        }
        AccountsMessage::RepairTyped(id, text) => {
            if let Some(state) = settings.page.as_mut().filter(|it| it.account.is_none()) {
                state.account = card_of(state, &id).map(|card| AccountCard {
                    inline: true,
                    ..card
                });
            }
            with_card(settings, |card| {
                if card.inline {
                    card.set_field(AccountField::Password, text);
                }
            });
        }
        AccountsMessage::Provider(provider) => {
            with_card(settings, |card| {
                card.provider_locked = true;
                card.servers_toggled = false;
                card.choose_provider(provider);
                card.servers_open = provider.is_none();
            });
        }
        AccountsMessage::ToggleServers => {
            with_card(settings, |card| {
                card.servers_open = !card.servers_open;
                card.servers_toggled = true;
            });
        }
        AccountsMessage::ToggleDetails => {
            with_card(settings, |card| card.details_open = !card.details_open)
        }
        AccountsMessage::ReenterPassword => {
            with_card(settings, |card| {
                card.password = Secret::new(String::new());
                card.error = None;
                card.details_open = false;
            });
            return operation::focus(PASSWORD_FIELD_ID);
        }
        AccountsMessage::CopyItQuestion => {
            if let Some(card) = card(settings) {
                return iced::clipboard::write(fill_template(
                    ctx.lang.text(Msg::SettingsAccountsItQuestion),
                    &[("{address}", card.address.trim())],
                ));
            }
        }
        AccountsMessage::OpenProvider => {
            if let Some(provider) = card(settings).and_then(|card| card.provider) {
                open_link(settings, provider.site(), ctx);
            }
        }
        AccountsMessage::SetLearn(id, learn) => {
            return change_account(settings, &id, ctx, |account| account.learn = learn);
        }
        AccountsMessage::ShowSuggestions(id) => actions.push(Action::ShowMailSuggestions(id)),
    }
    Task::none()
}

fn card(settings: &mut Settings) -> Option<&mut AccountCard> {
    settings.page.as_mut()?.account.as_mut()
}

fn with_card(settings: &mut Settings, edit: impl FnOnce(&mut AccountCard)) {
    if let Some(card) = card(settings) {
        edit(card);
    }
}

fn card_of(state: &SettingsState, id: &str) -> Option<AccountCard> {
    let saved = saved_accounts(state);
    let account = saved.iter().find(|account| account.id == id);
    account.map(AccountCard::editing)
}

fn open_link(settings: &mut Settings, address: &str, ctx: &Ctx<'_>) {
    if let Err(reason) = (ctx.services.open_link)(address) {
        with_card(settings, |card| {
            card.error = Some(MailError::Protocol(reason))
        });
    }
}

fn accounts_message(message: AccountsMessage) -> Message {
    Message::Settings(SettingsMessage::Accounts(message))
}

/// Starts the check of the card with `login`.
fn start_check(card: &mut AccountCard, login: Login, ctx: &Ctx<'_>) -> Task<Message> {
    let id = card
        .editing
        .as_ref()
        .map_or("check", |saved| saved.id.as_str())
        .to_owned();
    let Some(account) = card.account(&id) else {
        return Task::none();
    };
    card.phase = Phase::Checking;
    card.error = None;
    card.details_open = false;
    card.generation = card.generation.wrapping_add(1);
    let generation = card.generation;
    let job = CheckJob { account, login };
    let check = ctx.services.check_mail;
    Task::perform(
        tokio::task::spawn_blocking(move || check(&job)),
        move |joined| {
            accounts_message(AccountsMessage::Checked {
                generation,
                result: joined.unwrap_or_else(|join| Err(MailError::Protocol(join.to_string()))),
            })
        },
    )
}

fn check(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(card) = card(settings).filter(|card| card.can_check()) else {
        return Task::none();
    };
    let chosen = if card.password_typed() {
        Some(card.password.clone())
    } else {
        card.editing.as_ref().and_then(|saved| {
            ctx.mail_secrets
                .get(&saved.id, SecretKind::AppPassword)
                .ok()
                .flatten()
                .map(|kept| Secret::new(kept.to_string()))
        })
    };
    match chosen {
        Some(password) => start_check(card, Login::AppPassword(password), ctx),
        None => {
            card.error = Some(MailError::PasswordRejected(Detail::default()));
            Task::none()
        }
    }
}

fn sign_in(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(card) = card(settings).filter(|card| card.can_sign_in()) else {
        return Task::none();
    };
    card.phase = Phase::SigningIn;
    card.error = None;
    card.generation = card.generation.wrapping_add(1);
    card.wait = crate::accounts::WaitHandle(Default::default());
    card.link = crate::accounts::SignInLink::default();
    let generation = card.generation;
    let job = OutlookJob {
        address: card.address.trim().to_owned(),
        language: ctx.lang,
        cancel: Arc::clone(&card.wait.0),
        link: card.link.clone(),
    };
    let sign_in = ctx.services.sign_in_outlook;
    Task::perform(
        tokio::task::spawn_blocking(move || sign_in(&job)),
        move |joined| {
            accounts_message(AccountsMessage::SignedIn {
                generation,
                result: joined.unwrap_or_else(|join| Err(MailError::Protocol(join.to_string()))),
            })
        },
    )
}

/// The browser came back: the refresh token waits for Save, the access token
/// goes to the check that lists the folders.
fn signed_in(
    settings: &mut Settings,
    generation: u64,
    result: Result<OutlookTokens, MailError>,
    ctx: &Ctx<'_>,
) -> Task<Message> {
    let waited_for =
        |card: &&mut AccountCard| card.generation == generation && card.phase == Phase::SigningIn;
    let Some(card) = card(settings).filter(waited_for) else {
        return Task::none();
    };
    match result {
        Ok(tokens) => {
            card.refresh_token = Some(tokens.refresh);
            card.signed_in_address = tokens.address;
            card.phase = Phase::Idle;
            // A saved account has its folders chosen already: the sign-in is kept as soon as
            // the check shows that it works, without a second Save.
            card.signed_in_again = card.editing.is_some();
            card.connect_after_check = card.signed_in_again;
            start_check(card, Login::AccessToken(tokens.access), ctx)
        }
        Err(error) => {
            card.phase = Phase::Idle;
            card.error = Some(error);
            Task::none()
        }
    }
}

fn save(settings: &mut Settings, ctx: &Ctx<'_>) -> Task<Message> {
    let Some(state) = settings.page.as_mut() else {
        return Task::none();
    };
    let mut accounts = saved_accounts(state);
    let Some(card) = state.account.as_mut() else {
        return Task::none();
    };
    let needs_login = card.editing.is_none() && card.kind == MailKind::Outlook;
    if !card.can_save() || (needs_login && card.refresh_token.is_none()) {
        return Task::none();
    }
    let id = match &card.editing {
        Some(saved) => saved.id.clone(),
        None => {
            let taken: Vec<&str> = accounts.iter().map(|account| account.id.as_str()).collect();
            derive_mail_account_id(&card.address, &taken)
        }
    };
    let Some(account) = card.account(&id) else {
        return Task::none();
    };
    if let Err(error) = keep_secrets(card, &id, ctx) {
        card.error = Some(error);
        return Task::none();
    }
    card.error = None;
    card.write_note = None;
    card.announce = (card.editing.is_none() || card.signed_in_again).then(|| id.clone());
    match accounts.iter_mut().find(|known| known.id == id) {
        Some(known) => *known = account,
        None => accounts.push(account),
    }
    write_setting(settings, SettingChange::MailAccounts(accounts), ctx)
}

fn keep_secrets(card: &AccountCard, id: &str, ctx: &Ctx<'_>) -> Result<(), MailError> {
    if card.password_typed() {
        ctx.mail_secrets
            .set(id, SecretKind::AppPassword, card.password.expose())?;
    }
    if let Some(refresh) = &card.refresh_token {
        ctx.mail_secrets
            .set(id, SecretKind::RefreshToken, refresh.expose())?;
    }
    Ok(())
}

/// Writes the folders `keep` the account reads; a folder that leaves with mails in the index asks
/// first. `keep` empty reads every folder; leaving every folder is not a state.
fn ask_folders(
    settings: &mut Settings,
    id: String,
    keep: Vec<String>,
    ctx: &Ctx<'_>,
) -> Task<Message> {
    let Some(page) = settings.page.as_ref() else {
        return Task::none();
    };
    let Some(current) = saved_accounts(page)
        .into_iter()
        .find(|saved| saved.id == id)
    else {
        return Task::none();
    };
    let listed = page
        .mail_facts
        .as_ref()
        .and_then(|facts| facts.iter().find(|known| known.id == id))
        .map(|facts| facts.folders.clone())
        .unwrap_or_default();
    let reads = |name: &str, list: &[String]| list.is_empty() || list.iter().any(|f| f == name);
    let going: Vec<&crate::facts::MailFolderFact> = listed
        .iter()
        .filter(|folder| reads(&folder.name, &current.folders) && !reads(&folder.name, &keep))
        .collect();
    if listed.is_empty() || (!keep.is_empty() && going.len() == listed.len()) {
        return Task::none();
    }
    let mails: u64 = going.iter().map(|folder| folder.mails).sum();
    if mails == 0 {
        return change_account(settings, &id, ctx, |edited| edited.folders = keep);
    }
    let leaving: Vec<String> = going.iter().map(|folder| folder.name.clone()).collect();
    if let Some(open) = settings.page.as_mut() {
        open.ask(Asking::LeaveFolders(FolderLeave {
            account: id,
            keep,
            leaving,
            mails,
        }));
    }
    Task::none()
}

/// The account stops reading the folders, and their mails leave the index.
pub fn leave_folders(
    settings: &mut Settings,
    leave: FolderLeave,
    ctx: &Ctx<'_>,
    actions: &mut Vec<Action>,
) -> Task<Message> {
    actions.push(Action::RemoveFolderMails {
        account: leave.account.clone(),
        folders: leave.leaving,
    });
    change_account(settings, &leave.account, ctx, |account| {
        account.folders = leave.keep;
    })
}

/// Takes the mailbox out of the config; its secrets go once the file is written.
pub fn remove(settings: &mut Settings, id: &str, ctx: &Ctx<'_>) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        let mut accounts = saved_accounts(state);
        accounts.retain(|account| account.id != id);
        Some(SettingChange::MailAccounts(accounts))
    })
}

/// The secrets of the accounts a written list no longer has. A secret left
/// behind is harmless, an account without its password is not, so this runs
/// only after the write.
pub fn forget_removed(
    before: &[MailAccount],
    kept: &[MailAccount],
    ctx: &Ctx<'_>,
) -> Result<(), MailError> {
    before
        .iter()
        .filter(|old| !kept.iter().any(|account| account.id == old.id))
        .try_for_each(|old| {
            [SecretKind::AppPassword, SecretKind::RefreshToken]
                .into_iter()
                .try_for_each(|kind| ctx.mail_secrets.forget(&old.id, kind))
        })
}

/// Holds or resumes the sync of one mailbox: a flag in its config entry,
/// which the sync reads.
fn toggle_pause(settings: &mut Settings, id: &str, ctx: &Ctx<'_>) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        with_pause_toggled(saved_accounts(state), id).map(SettingChange::MailAccounts)
    })
}

/// Writes the accounts with `edit` done to the one called `id`.
fn change_account(
    settings: &mut Settings,
    id: &str,
    ctx: &Ctx<'_>,
    edit: impl FnOnce(&mut MailAccount),
) -> Task<Message> {
    in_settings(settings, ctx, |state| {
        with_account_changed(saved_accounts(state), id, edit).map(SettingChange::MailAccounts)
    })
}

/// The accounts with `edit` done to the one called `id`; none for an unknown id.
pub fn with_account_changed(
    mut accounts: Vec<MailAccount>,
    id: &str,
    edit: impl FnOnce(&mut MailAccount),
) -> Option<Vec<MailAccount>> {
    edit(accounts.iter_mut().find(|account| account.id == id)?);
    Some(accounts)
}

/// The accounts with the pause flag of `id` turned over; none for an unknown id.
pub fn with_pause_toggled(accounts: Vec<MailAccount>, id: &str) -> Option<Vec<MailAccount>> {
    with_account_changed(accounts, id, |account| account.paused = !account.paused)
}
