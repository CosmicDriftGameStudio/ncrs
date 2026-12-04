use super::*;
use ncrs_index::{DocumentFields, Index};

pub const THIS_YEAR: i32 = 2026;

/// Ids come from a real index: only the index hands them out.
pub fn stored_queries() -> Vec<SavedQuery> {
    let dir = tempfile::TempDir::new().unwrap();
    let mut index = Index::create_plain(&dir.path().join("index.db")).unwrap();
    for (name, year) in [("Company A 2024", 2024), ("Taxes 2023", 2023)] {
        let spec = QuerySpec {
            year: Some(year),
            ..QuerySpec::default()
        };
        index.save_query(name, &spec).unwrap();
    }
    index.saved_queries().unwrap()
}

pub fn hit(name: &str, missing: bool) -> QueryHit {
    QueryHit {
        path: PathBuf::from(format!("archive/{name}")),
        fields: DocumentFields::default(),
        missing,
        stamp: None,
        missing_since: None,
        from_mail: None,
    }
}

pub fn loaded_list() -> SavedQueries {
    let mut list = SavedQueries::new(THIS_YEAR);
    list.loaded(stored_queries());
    list.select(0);
    list
}

pub fn ran_list() -> SavedQueries {
    let mut list = loaded_list();
    let (serial, _) = list.begin_run().unwrap();
    list.ran(
        serial,
        vec![hit("a.pdf", false), hit("b.pdf", false), hit("c.pdf", true)],
    );
    list
}

pub fn amount(minor_units: i64, currency: &str) -> Amount {
    Amount {
        minor_units,
        currency: ncrs_index::Currency::new(currency).unwrap(),
    }
}

pub fn hit_with(amount: Option<Amount>, missing: bool) -> QueryHit {
    QueryHit {
        fields: DocumentFields {
            amount,
            ..DocumentFields::default()
        },
        ..hit("x.pdf", missing)
    }
}
