use super::*;
use ncrs_index::DocumentFields;

pub const THIS_YEAR: i32 = 2026;

/// What an index lists after saving these two: numbered as saved, ordered by
/// name.
pub fn stored_queries() -> Vec<SavedQuery> {
    [(1, "Company A 2024", 2024), (2, "Taxes 2023", 2023)]
        .map(|(number, name, year)| SavedQuery {
            id: SavedQueryId::from_number(number),
            name: name.to_owned(),
            spec: QuerySpec {
                year: Some(year),
                ..QuerySpec::default()
            },
        })
        .into()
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
