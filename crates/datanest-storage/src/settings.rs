//! Convenience accessors over the generic app_settings table.

use crate::{DbResultExt, Storage};
use datanest_core::model::now_iso;
use datanest_core::Result;
use rusqlite::params;

impl Storage {
    pub fn get_setting(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let conn = self.conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .ok();
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn set_setting(&self, key: &str, value: &serde_json::Value) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO app_settings (key, value_json, updated_at) VALUES (?1,?2,?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
             updated_at = excluded.updated_at",
            params![key, crate::json(value), now_iso()],
        )
        .db()?;
        Ok(())
    }
}
