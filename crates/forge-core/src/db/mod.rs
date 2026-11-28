pub mod migrations;
pub mod repo;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::Connection;
use rusqlite::backup::Backup;

use crate::error::{ForgeError, Result};

/// Thread-safe SQLite database handle with numbered migrations applied at open time.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations::apply(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations::apply(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| ForgeError::Database(rusqlite::Error::InvalidQuery))?;
        f(&guard)
    }

    pub fn with_conn_mut<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| ForgeError::Database(rusqlite::Error::InvalidQuery))?;
        f(&mut guard)
    }

    /// Create a consistent SQLite snapshot at `dest_path` using SQLite's online backup API.
    pub fn backup_to_path(&self, dest_path: &Path) -> Result<()> {
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if dest_path.exists() {
            std::fs::remove_file(dest_path)?;
        }
        let mut dst = Connection::open(dest_path)?;
        self.with_conn(|src| {
            let backup = Backup::new(src, &mut dst)?;
            backup.run_to_completion(16, Duration::from_millis(5), None)?;
            Ok(())
        })
    }

    /// Restore the live database from a SQLite snapshot at `src_path` and apply any pending migrations.
    pub fn restore_from_path(&self, src_path: &Path) -> Result<()> {
        let src = Connection::open(src_path)?;
        self.with_conn_mut(|dst| {
            {
                let backup = Backup::new(&src, dst)?;
                backup.run_to_completion(16, Duration::from_millis(5), None)?;
            }
            dst.pragma_update(None, "foreign_keys", "ON")?;
            migrations::apply(dst)?;
            Ok(())
        })
    }
}
