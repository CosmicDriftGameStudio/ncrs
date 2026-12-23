use std::path::PathBuf;

use rusqlite::types::{FromSql, FromSqlError};
use rusqlite::{Connection, Params, Row};

use crate::error::IndexError;

/// An enum stored as one word per variant. A word the column does not know is
/// `IndexError::CorruptValue` with that column.
macro_rules! stored_word {
    (
        $(#[$meta:meta])*
        $visibility:vis enum $name:ident in $column:literal {
            $($(#[$variant_meta:meta])* $variant:ident => $word:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        $visibility enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            pub(in crate) fn parse(value: &str) -> Result<Self, $crate::error::IndexError> {
                match value {
                    $($word => Ok(Self::$variant),)+
                    other => Err($crate::model::corrupt($column, other)),
                }
            }

            $visibility fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $word,)+
                }
            }
        }

        impl rusqlite::types::ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
                Ok(self.as_str().into())
            }
        }

        impl rusqlite::types::FromSql for $name {
            fn column_result(
                value: rusqlite::types::ValueRef<'_>,
            ) -> rusqlite::types::FromSqlResult<Self> {
                Self::parse(value.as_str()?).map_err($crate::rows::unreadable)
            }
        }
    };
}
/// Carries an `IndexError` through rusqlite; `From<rusqlite::Error>` takes it out again.
pub fn unreadable(error: IndexError) -> FromSqlError {
    FromSqlError::Other(Box::new(error))
}

pub fn first_column<T: FromSql>(row: &Row<'_>) -> rusqlite::Result<T> {
    row.get(0)
}

pub fn path_column(row: &Row<'_>, column: &str) -> rusqlite::Result<PathBuf> {
    row.get::<_, String>(column).map(PathBuf::from)
}

pub trait Rows {
    fn list<T, C, E>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row<'_>) -> Result<T, E>,
    ) -> Result<C, IndexError>
    where
        C: FromIterator<T>,
        E: From<rusqlite::Error>,
        IndexError: From<E>;

    /// The first row, `None` if there is none.
    fn first<T, E>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row<'_>) -> Result<T, E>,
    ) -> Result<Option<T>, IndexError>
    where
        E: From<rusqlite::Error>,
        IndexError: From<E>;
}

impl Rows for Connection {
    fn list<T, C, E>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row<'_>) -> Result<T, E>,
    ) -> Result<C, IndexError>
    where
        C: FromIterator<T>,
        E: From<rusqlite::Error>,
        IndexError: From<E>,
    {
        let mut statement = self.prepare(sql)?;
        let found = statement
            .query_and_then(params, read)?
            .collect::<Result<C, E>>()?;
        Ok(found)
    }

    fn first<T, E>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row<'_>) -> Result<T, E>,
    ) -> Result<Option<T>, IndexError>
    where
        E: From<rusqlite::Error>,
        IndexError: From<E>,
    {
        let mut statement = self.prepare(sql)?;
        let found = statement.query_and_then(params, read)?.next().transpose()?;
        Ok(found)
    }
}
