//! Tests of the time and path forms that need no fixture.

use super::*;
use std::time::Duration;

// A Windows `SystemTime` ends in the year 30828, well before chrono's
// calendar does, so there the case cannot arise.
#[cfg(not(windows))]
#[test]
fn a_time_chrono_cannot_hold_is_no_date_and_does_not_panic() {
    let far_future = UNIX_EPOCH + Duration::from_secs(u64::MAX >> 1);
    assert!(local_time(far_future).is_none());
    assert_eq!(time(Some(far_future)), "");
    assert_eq!(
        time_in(Some(far_future), DateFormat::default(), Language::English),
        ""
    );
}

#[test]
fn ordinary_times_before_and_after_the_epoch_are_dates() {
    assert!(local_time(UNIX_EPOCH + Duration::from_secs(1_700_000_000)).is_some());
    assert!(local_time(UNIX_EPOCH - Duration::from_secs(86_400 * 365)).is_some());
    assert!(!time(Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000))).is_empty());
}

#[test]
fn paths_below_home_are_shown_with_a_tilde() {
    let home = Path::new("/home/user");
    assert_eq!(shown_path(home, home), "~");
    assert_eq!(
        shown_path(&home.join("Documents"), home),
        format!("~{}Documents", std::path::MAIN_SEPARATOR)
    );
    assert_eq!(shown_path(Path::new("/srv/files"), home), "/srv/files");
}
