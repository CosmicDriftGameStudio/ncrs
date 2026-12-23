//! What the local model reads out of the PDFs of a real archive, printed to stdout.

#![allow(
    clippy::print_stdout,
    clippy::use_debug,
    reason = "the test reports on stdout; Debug output in the test report"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ncrs_index::DocumentFields;
use ncrs_intake::{PdfText, TextChain};

fn pdfs_below(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut listed: Vec<_> = entries.flatten().collect();
    listed.sort_by_key(fs::DirEntry::path);
    for entry in listed {
        let path = entry.path();
        if path.is_dir() {
            pdfs_below(&path, found);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            found.push(path);
        }
    }
}

/// Every `step`-th PDF below `folder`, `count` of them: a spread over the years.
fn spread_of_pdfs(folder: &Path, count: usize) -> Vec<PathBuf> {
    let mut all = Vec::new();
    pdfs_below(folder, &mut all);
    let step = all.len().div_euclid(count).max(1);
    all.into_iter().step_by(step).take(count).collect()
}

#[test]
#[ignore = "reads NCRS_PROTOCOL_ARCHIVE and runs the model from NCRS_AI_MODELS_DIR"]
fn ai_fields_on_archive_pdfs() {
    use ncrs_ai::{ExtractionRequest, Provider as _, CONFIDENT, LOCAL_MODEL};
    use ncrs_index::{Field, KindCatalog};

    let archive = PathBuf::from(std::env::var_os("NCRS_PROTOCOL_ARCHIVE").unwrap());
    let models = PathBuf::from(std::env::var_os("NCRS_AI_MODELS_DIR").unwrap());
    let model = ncrs_ai::LazyLocalModel::shared(
        models.join(LOCAL_MODEL.name),
        LOCAL_MODEL,
        std::num::NonZeroU32::new(4).unwrap(),
        std::num::NonZeroU32::new(4096).unwrap(),
    );
    let mut chain = TextChain::new();
    chain = chain.with_source(PdfText::load_shipped().expect("pdfium is not found"));
    let mut files = spread_of_pdfs(&archive.join("Bank"), 10);
    files.extend(spread_of_pdfs(&archive.join("Versicherung"), 10));
    let kinds = Arc::new(KindCatalog::built_in());
    let (mut with_text, mut sender_hit, mut kind_hit) = (0, 0, 0);
    let mut total_secs: f64 = 0.0;
    let mut asked = 0;
    for (position, path) in files.iter().enumerate() {
        let Some(text) = chain.extract(path).ok().flatten() else {
            println!("doc {position}: no text {}", path.display());
            continue;
        };
        with_text += 1;
        let started = std::time::Instant::now();
        let answer = model.extract(&ExtractionRequest {
            text,
            open_fields: vec![Field::Sender, Field::Kind, Field::Date],
            known: DocumentFields::default(),
            source: archive.clone(),
            kinds: Arc::clone(&kinds),
            language: ncrs_index::KindLanguage::German,
            judge_document: false,
        });
        let secs = started.elapsed().as_secs_f64();
        asked += 1;
        total_secs += secs;
        let confident = |field: Field| {
            let extraction = answer.as_ref().ok()?;
            extraction
                .fields
                .iter()
                .find(|found| found.field == field && found.confidence >= CONFIDENT)
                .map(|found| found.value.clone())
        };
        let (sender, kind) = (confident(Field::Sender), confident(Field::Kind));
        sender_hit += usize::from(sender.is_some());
        kind_hit += usize::from(kind.is_some());
        println!("doc {position}: {secs:.1}s sender {sender:?} kind {kind:?}");
    }
    println!(
        "p0: documents {} with text {with_text} asked {asked} mean {:.1}s sender {sender_hit} kind {kind_hit}",
        files.len(),
        total_secs / f64::from(u32::try_from(asked.max(1)).unwrap())
    );
}
