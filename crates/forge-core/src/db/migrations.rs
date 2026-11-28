use std::sync::OnceLock;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::error::Result;

const SCHEMA_V1: &str = include_str!("../../migrations/0001_initial_schema.sql");
const SCHEMA_V2: &str = include_str!("../../migrations/0002_history_notes.sql");

pub const LATEST_VERSION: i64 = 2;

fn migrations() -> &'static Migrations<'static> {
    static MIGRATIONS: OnceLock<Migrations<'static>> = OnceLock::new();
    MIGRATIONS.get_or_init(|| Migrations::new(vec![M::up(SCHEMA_V1), M::up(SCHEMA_V2)]))
}

pub fn apply(conn: &mut Connection) -> Result<()> {
    migrations().to_latest(conn)?;
    Ok(())
}

pub fn validate() -> Result<()> {
    migrations().validate()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_validate_and_apply_idempotently() {
        validate().unwrap();
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn).unwrap();
        apply(&mut conn).unwrap();
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(v, LATEST_VERSION);
    }
}
