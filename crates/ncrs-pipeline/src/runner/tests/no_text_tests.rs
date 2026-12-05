use super::*;

/// Reads nothing out of the first file and finishes both.
#[derive(Debug)]
struct EmptyReader;

impl Step for EmptyReader {
    fn name(&self) -> &'static str {
        "text"
    }

    fn run(&self, item: &mut Item, _now: SystemTime) -> Result<StepOutcome, String> {
        item.no_text = file_name(&item.path) == "file-1.pdf";
        Ok(StepOutcome::Finished)
    }
}

#[test]
fn a_file_without_text_is_listed_as_a_read_error_and_counted_as_done() {
    let (_dir, location) = numbered_files(2);
    let runner = start(
        workers(2),
        vec![Box::new(EmptyReader)],
        &location,
        Arc::new(FixedClock),
    );

    let report = runner.wait_for("both handled", |snapshot| {
        is_idle(snapshot) && snapshot.steps[0].done == 2
    });

    assert_eq!(report.steps[0].failed, 0);
    assert_eq!(report.errors.len(), 1);
    let error = &report.errors[0];
    assert_eq!(error.file, location.path.join("file-1.pdf"));
    assert_eq!(
        FailureKind::of_message(&error.message),
        Some(FailureKind::NoText)
    );
    assert!(!report.is_superseded(error));
    assert_eq!(report.attempts_of(&error.file), 1);
    assert_eq!(report.attempts_of(&location.path.join("file-2.pdf")), 0);
}
