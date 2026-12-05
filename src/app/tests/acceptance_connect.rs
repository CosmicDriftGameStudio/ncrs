//! The Connect board as the whole app window shows it: the Accounts page without a mailbox, the
//! wait for the browser, the three dialogs and the ways a connection fails.

use crate::app::tests::support::acceptance_connect::*;
use crate::app::tests::support::shots::matches_snapshot;
use ncrs_mail::{Detail, MailError};

#[tokio::test]
async fn connect_without_a_mailbox_offers_the_three_tiles() {
    matches_snapshot(&connect_app(), "acceptance_connect_tiles");
}

#[tokio::test]
async fn connect_outlook_waits_for_the_browser() {
    matches_snapshot(&outlook_waiting_app(), "acceptance_connect_browser_wait");
}

#[tokio::test]
async fn connect_gmail_asks_for_the_app_password() {
    matches_snapshot(&gmail_app(), "acceptance_connect_gmail");
}

#[tokio::test]
async fn connect_imap_asks_for_address_and_password() {
    matches_snapshot(&imap_app(), "acceptance_connect_imap");
}

#[tokio::test]
async fn connect_imap_password_refused() {
    matches_snapshot(
        &imap_failed_app(
            imap_app(),
            MailError::PasswordRejected(Detail::new(
                "imap.gmx.net:993",
                "[AUTHENTICATIONFAILED] Invalid credentials",
            )),
        ),
        "acceptance_connect_imap_rejected",
    );
}

#[tokio::test]
async fn connect_imap_server_not_found() {
    matches_snapshot(
        &imap_failed_app(
            imap_company_app(),
            MailError::HostNotFound(Detail::new("mail.firma.example:993", "")),
        ),
        "acceptance_connect_imap_not_found",
    );
}

#[tokio::test]
async fn connect_outlook_sign_in_cancelled() {
    matches_snapshot(
        &outlook_failed_app(MailError::LoginCancelled),
        "acceptance_connect_outlook_cancelled",
    );
}

#[tokio::test]
async fn connect_outlook_access_denied() {
    matches_snapshot(
        &outlook_failed_app(MailError::AccessDenied),
        "acceptance_connect_outlook_denied",
    );
}

#[tokio::test]
async fn connect_outlook_timed_out() {
    matches_snapshot(
        &outlook_failed_app(MailError::TimedOut),
        "acceptance_connect_outlook_timed_out",
    );
}

#[tokio::test]
async fn connect_outlook_connected_after_the_sign_in() {
    matches_snapshot(
        &outlook_connected_app(),
        "acceptance_connect_outlook_connected",
    );
}

#[tokio::test]
async fn connect_imap_connected_after_the_check() {
    matches_snapshot(&imap_connected_app(), "acceptance_connect_imap_connected");
}
