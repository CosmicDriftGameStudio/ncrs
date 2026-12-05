//! What the end-to-end tests read off the filing module.

use crate::app::App;

pub fn is_ready(app: &App) -> bool {
    app.filing_module_for_test()
        .is_some_and(|module| matches!(module.phase(), crate::filing::Phase::Ready))
}

pub fn documents_indexed(app: &App) -> Option<u64> {
    let counts = app
        .filing_module_for_test()?
        .hermes_counts_reader()?
        .read()
        .ok()?;
    let documents = [counts.inbox, counts.archive]
        .iter()
        .map(|of| of.new + of.planned + of.in_review + of.filed)
        .sum();
    Some(documents)
}
