//! The search for documents without text and the reading of what it finds.
use crate::app::*;

/// Whether anybody asked for the search. The automatic ones (after the download, at start) stay
/// silent where nothing can be done; the button says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum TextlessSearch {
    Quiet,
    OnRequest,
}

/// A document without text only gains from the new OCR models when it is a scan: a picture or
/// a PDF. Everything else has no text by nature, and queueing it again would run the whole
/// pipeline over it for nothing.
pub(in crate::app) fn only_what_ocr_reads(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths
        .into_iter()
        .filter(|path| {
            ncrs_intake::is_image_file(path)
                || path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
        })
        .collect()
}

impl App {
    /// Scans taken in before the OCR models were there hold no text; the
    /// finder runs on a blocking thread, the pipeline queues what it finds.
    pub(in crate::app) fn read_textless_again(&mut self, search: TextlessSearch) -> Task<Message> {
        let models_installed = ncrs_settings::ocr_models_present(
            self.hermes
                .index_path
                .as_deref()
                .and_then(crate::filing::ocr_models_dir)
                .as_deref(),
        );
        let available_finder = self
            .hermes
            .filing
            .as_ref()
            .and_then(ncrs_filing::filing::FilingModule::process_again_finder);
        let Some(finder) = available_finder.filter(|_| models_installed) else {
            if search == TextlessSearch::OnRequest {
                let text = self
                    .lang
                    .text(ncrs_i18n::Msg::StatusHermesTextlessSearchUnavailable);
                return self.show_notice(text.to_owned());
            }
            return Task::none();
        };
        Task::perform(
            tokio::task::spawn_blocking(move || finder.without_text().map(only_what_ocr_reads)),
            move |joined| {
                let result = joined.unwrap_or_else(|err| Err(err.to_string()));
                Message::HermesFile(match search {
                    TextlessSearch::Quiet => {
                        crate::messages::HermesFileMessage::TextlessFound(result)
                    }
                    TextlessSearch::OnRequest => {
                        crate::messages::HermesFileMessage::TextlessFoundOnRequest(result)
                    }
                })
            },
        )
    }
}
