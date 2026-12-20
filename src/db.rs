use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Result};

/// Exact sentinel Ditto uses in Main.stickyClipOrder for non-sticky rows.
pub const INVALID_STICKY: f64 = -2147483647.0;

#[derive(Clone, Debug)]
pub struct ClipEntry {
    pub id: i64,
    pub date: i64,
    pub text: String,
    pub dont_auto_delete: bool,
    pub is_group: bool,
    pub parent_id: i64,
    pub quick_paste: String,
    pub sticky_order: f64,
    pub has_image: bool,
    pub has_files: bool,
}

impl ClipEntry {
    pub fn is_sticky(&self) -> bool {
        self.sticky_order > INVALID_STICKY + 1.0 && self.sticky_order != 0.0
    }
}

#[derive(Clone, Debug)]
pub struct ClipFormatBlob {
    pub format_name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct GroupEntry {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct DbStats {
    pub total_clips: i64,
    pub sticky_clips: i64,
    pub groups: i64,
    pub db_size_bytes: u64,
}

pub struct DittoDb {
    conn: Connection,
    path: PathBuf,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl DittoDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let conn = Connection::open(path)?;

        // Fast, safe, low-RAM SQLite pragmas compatible with existing Ditto.db
        let _ = conn.execute_batch(
            "PRAGMA busy_timeout = 3000;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -4000;",
        );

        let db = Self {
            conn,
            path: path.to_path_buf(),
        };
        db.ensure_schema()?;
        Ok(db)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Ensures the exact Ditto SQLite schema exists without touching existing data.
    fn ensure_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS Main(
                lID INTEGER PRIMARY KEY AUTOINCREMENT,
                lDate INTEGER,
                mText TEXT,
                lShortCut INTEGER,
                lDontAutoDelete INTEGER,
                CRC INTEGER,
                bIsGroup INTEGER,
                lParentID INTEGER,
                QuickPasteText TEXT,
                clipOrder REAL,
                clipGroupOrder REAL,
                globalShortCut INTEGER,
                lastPasteDate INTEGER,
                stickyClipOrder REAL,
                stickyClipGroupOrder REAL,
                MoveToGroupShortCut INTEGER,
                GlobalMoveToGroupShortCut INTEGER
            );
            CREATE TABLE IF NOT EXISTS Data(
                lID INTEGER PRIMARY KEY AUTOINCREMENT,
                lParentID INTEGER,
                strClipBoardFormat TEXT,
                ooData BLOB
            );
            CREATE TABLE IF NOT EXISTS Types(
                lID INTEGER PRIMARY KEY AUTOINCREMENT,
                TypeText TEXT
            );
            CREATE TABLE IF NOT EXISTS CopyBuffers(
                lID INTEGER PRIMARY KEY AUTOINCREMENT,
                lClipID INTEGER,
                lCopyBuffer INTEGER
            );
            CREATE TABLE IF NOT EXISTS MainDeletes(
                clipID INTEGER,
                modifiedDate
            );
            CREATE INDEX IF NOT EXISTS Data_ParentId_Format
                ON Data(lParentID COLLATE BINARY ASC, strClipBoardFormat COLLATE NOCASE ASC);
            CREATE INDEX IF NOT EXISTS Main_TopLevelParentID
                ON Main(lParentId ASC, stickyClipOrder DESC, bIsGroup ASC, clipOrder DESC);
            CREATE INDEX IF NOT EXISTS Main_TopLevel
                ON Main(stickyClipOrder DESC, bIsGroup ASC, clipOrder DESC);
            CREATE INDEX IF NOT EXISTS Main_InGroup2
                ON Main(lParentId ASC, stickyClipGroupOrder DESC, bIsGroup ASC, clipGroupOrder DESC);
            CREATE INDEX IF NOT EXISTS Main_CRC
                ON Main(CRC ASC);",
        )?;

        // Add any missing columns on very old Ditto.db files safely
        let migrations = [
            "ALTER TABLE Main ADD COLUMN clipOrder REAL",
            "ALTER TABLE Main ADD COLUMN clipGroupOrder REAL",
            "ALTER TABLE Main ADD COLUMN globalShortCut INTEGER",
            "ALTER TABLE Main ADD COLUMN lastPasteDate INTEGER",
            "ALTER TABLE Main ADD COLUMN stickyClipOrder REAL",
            "ALTER TABLE Main ADD COLUMN stickyClipGroupOrder REAL",
            "ALTER TABLE Main ADD COLUMN MoveToGroupShortCut INTEGER",
            "ALTER TABLE Main ADD COLUMN GlobalMoveToGroupShortCut INTEGER",
        ];
        for sql in migrations {
            let _ = self.conn.execute(sql, []);
        }

        Ok(())
    }

    fn next_clip_order(&self) -> f64 {
        let max_order: Option<f64> = self
            .conn
            .query_row("SELECT MAX(clipOrder) FROM Main", [], |r| r.get(0))
            .ok()
            .flatten();
        let now = unix_now() as f64;
        match max_order {
            Some(m) if m >= now => m + 1.0,
            _ => now,
        }
    }

    fn next_sticky_order(&self) -> f64 {
        let max_sticky: Option<f64> = self
            .conn
            .query_row(
                "SELECT MAX(stickyClipOrder) FROM Main WHERE stickyClipOrder > ?1",
                params![INVALID_STICKY + 1.0],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        match max_sticky {
            Some(m) if m > 0.0 => m + 1.0,
            _ => 1.0,
        }
    }

    /// Saves a new clipboard item with all its formats; deduplicates by CRC32 like Ditto.
    pub fn add_clip(
        &mut self,
        summary_text: &str,
        crc: u32,
        formats: &[ClipFormatBlob],
        max_clips: i64,
    ) -> Result<i64> {
        if formats.is_empty() {
            return Ok(-1);
        }

        let now = unix_now();
        let new_order = self.next_clip_order();
        let crc_i64 = crc as i64;

        // Check if identical clip already exists (deduplicate & bump to top, matching Ditto)
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT lID FROM Main WHERE CRC = ?1 AND COALESCE(bIsGroup, 0) = 0 LIMIT 1",
                params![crc_i64],
                |r| r.get(0),
            )
            .optional()?;

        if let Some(id) = existing {
            self.conn.execute(
                "UPDATE Main SET lDate = ?1, clipOrder = ?2, clipGroupOrder = ?2, lastPasteDate = ?1 WHERE lID = ?3",
                params![now, new_order, id],
            )?;
            return Ok(id);
        }

        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO Main (
                lDate, mText, lShortCut, lDontAutoDelete, CRC, bIsGroup, lParentID,
                QuickPasteText, clipOrder, clipGroupOrder, globalShortCut, lastPasteDate,
                stickyClipOrder, stickyClipGroupOrder, MoveToGroupShortCut, GlobalMoveToGroupShortCut
            ) VALUES (?1, ?2, 0, 0, ?3, 0, -1, '', ?4, ?4, 0, ?1, ?5, ?5, 0, 0)",
            params![now, summary_text, crc_i64, new_order, INVALID_STICKY],
        )?;
        let clip_id = tx.last_insert_rowid();

        {
            let mut stmt = tx.prepare(
                "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            )?;
            for fmt in formats {
                stmt.execute(params![clip_id, fmt.format_name, fmt.data])?;
            }
        }
        tx.commit()?;

        self.prune_old_clips(max_clips);
        Ok(clip_id)
    }

    /// Removes oldest unprotected, unpinned clips exceeding max_clips.
    fn prune_old_clips(&mut self, max_clips: i64) {
        if max_clips <= 0 {
            return;
        }
        let total: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM Main WHERE COALESCE(bIsGroup, 0) = 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let excess = total - max_clips;
        if excess <= 0 {
            return;
        }
        let ids: Vec<i64> = {
            let Ok(mut stmt) = self.conn.prepare(
                "SELECT lID FROM Main
                 WHERE COALESCE(bIsGroup, 0) = 0
                   AND COALESCE(lDontAutoDelete, 0) = 0
                   AND (stickyClipOrder IS NULL OR stickyClipOrder <= ?1 OR stickyClipOrder = 0)
                 ORDER BY COALESCE(clipOrder, lDate, 0) ASC
                 LIMIT ?2",
            ) else {
                return;
            };
            let Ok(rows) = stmt.query_map(params![INVALID_STICKY + 1.0, excess], |r| r.get(0))
            else {
                return;
            };
            rows.filter_map(|r| r.ok()).collect()
        };
        for id in ids {
            let _ = self.delete_clip(id);
        }
    }

    /// Query clips (top-level or inside a group) with instant search filter.
    pub fn query_clips(
        &self,
        search: &str,
        parent_group_id: i64,
        limit: i64,
    ) -> Result<Vec<ClipEntry>> {
        let trimmed = search.trim();
        let mut results = Vec::new();

        let sql = if trimmed.is_empty() {
            if parent_group_id < 0 {
                "SELECT
                    m.lID,
                    COALESCE(m.lDate, 0),
                    COALESCE(m.mText, ''),
                    COALESCE(m.lDontAutoDelete, 0),
                    COALESCE(m.bIsGroup, 0),
                    COALESCE(m.lParentID, -1),
                    COALESCE(m.QuickPasteText, ''),
                    COALESCE(m.stickyClipOrder, -2147483647.0),
                    EXISTS(SELECT 1 FROM Data d WHERE d.lParentID = m.lID AND d.strClipBoardFormat IN ('CF_DIB','CF_DIBV5','PNG')),
                    EXISTS(SELECT 1 FROM Data d WHERE d.lParentID = m.lID AND d.strClipBoardFormat = 'CF_HDROP')
                 FROM Main m
                 WHERE COALESCE(m.lParentID, -1) = -1 OR COALESCE(m.bIsGroup, 0) = 1
                 ORDER BY
                    CASE WHEN COALESCE(m.stickyClipOrder, -2147483647.0) > -2147483646.0 AND COALESCE(m.stickyClipOrder, 0.0) <> 0.0 THEN 0 ELSE 1 END ASC,
                    COALESCE(m.stickyClipOrder, -2147483647.0) DESC,
                    COALESCE(m.bIsGroup, 0) DESC,
                    COALESCE(m.clipOrder, m.lDate, 0) DESC
                 LIMIT ?1"
            } else {
                "SELECT
                    m.lID,
                    COALESCE(m.lDate, 0),
                    COALESCE(m.mText, ''),
                    COALESCE(m.lDontAutoDelete, 0),
                    COALESCE(m.bIsGroup, 0),
                    COALESCE(m.lParentID, -1),
                    COALESCE(m.QuickPasteText, ''),
                    COALESCE(m.stickyClipOrder, -2147483647.0),
                    EXISTS(SELECT 1 FROM Data d WHERE d.lParentID = m.lID AND d.strClipBoardFormat IN ('CF_DIB','CF_DIBV5','PNG')),
                    EXISTS(SELECT 1 FROM Data d WHERE d.lParentID = m.lID AND d.strClipBoardFormat = 'CF_HDROP')
                 FROM Main m
                 WHERE m.lParentID = ?2
                 ORDER BY
                    CASE WHEN COALESCE(m.stickyClipOrder, -2147483647.0) > -2147483646.0 AND COALESCE(m.stickyClipOrder, 0.0) <> 0.0 THEN 0 ELSE 1 END ASC,
                    COALESCE(m.stickyClipOrder, -2147483647.0) DESC,
                    COALESCE(m.bIsGroup, 0) DESC,
                    COALESCE(m.clipGroupOrder, m.clipOrder, m.lDate, 0) DESC
                 LIMIT ?1"
            }
        } else {
            // Search across ALL history regardless of group (just like Ditto's global search)
            "SELECT
                m.lID,
                COALESCE(m.lDate, 0),
                COALESCE(m.mText, ''),
                COALESCE(m.lDontAutoDelete, 0),
                COALESCE(m.bIsGroup, 0),
                COALESCE(m.lParentID, -1),
                COALESCE(m.QuickPasteText, ''),
                COALESCE(m.stickyClipOrder, -2147483647.0),
                EXISTS(SELECT 1 FROM Data d WHERE d.lParentID = m.lID AND d.strClipBoardFormat IN ('CF_DIB','CF_DIBV5','PNG')),
                EXISTS(SELECT 1 FROM Data d WHERE d.lParentID = m.lID AND d.strClipBoardFormat = 'CF_HDROP')
             FROM Main m
             WHERE m.mText LIKE ?2 ESCAPE '\\' OR COALESCE(m.QuickPasteText, '') LIKE ?2 ESCAPE '\\'
             ORDER BY
                CASE WHEN COALESCE(m.stickyClipOrder, -2147483647.0) > -2147483646.0 AND COALESCE(m.stickyClipOrder, 0.0) <> 0.0 THEN 0 ELSE 1 END ASC,
                COALESCE(m.stickyClipOrder, -2147483647.0) DESC,
                COALESCE(m.clipOrder, m.lDate, 0) DESC
             LIMIT ?1"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let map_row = |r: &rusqlite::Row<'_>| -> Result<ClipEntry> {
            Ok(ClipEntry {
                id: r.get(0)?,
                date: r.get(1)?,
                text: r.get(2)?,
                dont_auto_delete: r.get::<_, i64>(3)? != 0,
                is_group: r.get::<_, i64>(4)? != 0,
                parent_id: r.get(5)?,
                quick_paste: r.get(6)?,
                sticky_order: r.get(7)?,
                has_image: r.get::<_, i64>(8)? != 0,
                has_files: r.get::<_, i64>(9)? != 0,
            })
        };

        if trimmed.is_empty() {
            if parent_group_id < 0 {
                let rows = stmt.query_map(params![limit], map_row)?;
                for r in rows.flatten() {
                    results.push(r);
                }
            } else {
                let rows = stmt.query_map(params![limit, parent_group_id], map_row)?;
                for r in rows.flatten() {
                    results.push(r);
                }
            }
        } else {
            let escaped = trimmed
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let pattern = format!("%{}%", escaped);
            let rows = stmt.query_map(params![limit, pattern], map_row)?;
            for r in rows.flatten() {
                results.push(r);
            }
        }

        Ok(results)
    }

    /// Loads all saved clipboard formats for a clip ID.
    pub fn get_clip_formats(&self, clip_id: i64) -> Result<Vec<ClipFormatBlob>> {
        let mut stmt = self.conn.prepare(
            "SELECT strClipBoardFormat, ooData FROM Data WHERE lParentID = ?1",
        )?;
        let rows = stmt.query_map(params![clip_id], |r| {
            Ok(ClipFormatBlob {
                format_name: r.get(0)?,
                data: r.get(1)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// Gets the best full text for a clip (from CF_UNICODETEXT, CF_TEXT, or Main.mText).
    pub fn get_full_text(&self, clip_id: i64) -> String {
        if let Ok(formats) = self.get_clip_formats(clip_id) {
            for f in &formats {
                if f.format_name.eq_ignore_ascii_case("CF_UNICODETEXT") {
                    if let Some(s) = decode_utf16_bytes(&f.data) {
                        return s;
                    }
                }
            }
            for f in &formats {
                if f.format_name.eq_ignore_ascii_case("CF_TEXT") {
                    let end = f.data.iter().position(|&b| b == 0).unwrap_or(f.data.len());
                    return String::from_utf8_lossy(&f.data[..end]).into_owned();
                }
            }
        }
        self.conn
            .query_row(
                "SELECT COALESCE(mText, '') FROM Main WHERE lID = ?1",
                params![clip_id],
                |r| r.get(0),
            )
            .unwrap_or_default()
    }

    pub fn touch_pasted(&self, clip_id: i64, move_to_top: bool) {
        let now = unix_now();
        if move_to_top {
            let new_order = self.next_clip_order();
            let _ = self.conn.execute(
                "UPDATE Main SET lastPasteDate = ?1, clipOrder = ?2, clipGroupOrder = ?2 WHERE lID = ?3",
                params![now, new_order, clip_id],
            );
        } else {
            let _ = self.conn.execute(
                "UPDATE Main SET lastPasteDate = ?1 WHERE lID = ?2",
                params![now, clip_id],
            );
        }
    }

    pub fn toggle_sticky(&self, clip_id: i64) -> Result<bool> {
        let cur: f64 = self
            .conn
            .query_row(
                "SELECT COALESCE(stickyClipOrder, -2147483647.0) FROM Main WHERE lID = ?1",
                params![clip_id],
                |r| r.get(0),
            )
            .unwrap_or(INVALID_STICKY);

        let is_sticky = cur > INVALID_STICKY + 1.0 && cur != 0.0;
        let new_val = if is_sticky {
            INVALID_STICKY
        } else {
            self.next_sticky_order()
        };
        self.conn.execute(
            "UPDATE Main SET stickyClipOrder = ?1, stickyClipGroupOrder = ?1 WHERE lID = ?2",
            params![new_val, clip_id],
        )?;
        Ok(!is_sticky)
    }

    pub fn toggle_never_auto_delete(&self, clip_id: i64) -> Result<bool> {
        let cur: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(lDontAutoDelete, 0) FROM Main WHERE lID = ?1",
                params![clip_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let next = if cur != 0 { 0 } else { 1 };
        self.conn.execute(
            "UPDATE Main SET lDontAutoDelete = ?1 WHERE lID = ?2",
            params![next, clip_id],
        )?;
        Ok(next != 0)
    }

    pub fn delete_clip(&mut self, clip_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM Data WHERE lParentID = ?1", params![clip_id])?;
        tx.execute(
            "DELETE FROM CopyBuffers WHERE lClipID = ?1",
            params![clip_id],
        )?;
        // If deleting a group, move its children back to top-level instead of orphaning them
        tx.execute(
            "UPDATE Main SET lParentID = -1 WHERE lParentID = ?1",
            params![clip_id],
        )?;
        tx.execute("DELETE FROM Main WHERE lID = ?1", params![clip_id])?;
        tx.execute("DELETE FROM MainDeletes WHERE clipID = ?1", params![clip_id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_groups(&self) -> Vec<GroupEntry> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT lID, COALESCE(mText, 'Unnamed Group') FROM Main WHERE COALESCE(bIsGroup, 0) = 1 ORDER BY mText COLLATE NOCASE ASC",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([], |r| {
            Ok(GroupEntry {
                id: r.get(0)?,
                name: r.get(1)?,
            })
        }) else {
            return Vec::new();
        };
        rows.filter_map(|r| r.ok()).collect()
    }

    pub fn get_group_name(&self, group_id: i64) -> String {
        self.conn
            .query_row(
                "SELECT COALESCE(mText, 'Group') FROM Main WHERE lID = ?1",
                params![group_id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "Group".to_string())
    }

    pub fn create_group(&self, name: &str) -> Result<i64> {
        let now = unix_now();
        let order = self.next_clip_order();
        self.conn.execute(
            "INSERT INTO Main (
                lDate, mText, lShortCut, lDontAutoDelete, CRC, bIsGroup, lParentID,
                QuickPasteText, clipOrder, clipGroupOrder, globalShortCut, lastPasteDate,
                stickyClipOrder, stickyClipGroupOrder, MoveToGroupShortCut, GlobalMoveToGroupShortCut
            ) VALUES (?1, ?2, 0, 1, 0, 1, -1, '', ?3, ?3, 0, ?1, ?4, ?4, 0, 0)",
            params![now, name, order, INVALID_STICKY],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn move_to_group(&self, clip_id: i64, group_id: i64) -> Result<()> {
        let order = self.next_clip_order();
        self.conn.execute(
            "UPDATE Main SET lParentID = ?1, clipGroupOrder = ?2 WHERE lID = ?3",
            params![group_id, order, clip_id],
        )?;
        Ok(())
    }

    pub fn compact(&self) -> Result<()> {
        self.conn.execute_batch(
            "DELETE FROM Data WHERE lParentID NOT IN (SELECT lID FROM Main);
             DELETE FROM MainDeletes;
             PRAGMA wal_checkpoint(TRUNCATE);
             VACUUM;",
        )?;
        Ok(())
    }

    pub fn stats(&self) -> DbStats {
        let total_clips = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM Main WHERE COALESCE(bIsGroup, 0) = 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let sticky_clips = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM Main WHERE COALESCE(bIsGroup, 0) = 0 AND stickyClipOrder > ?1 AND stickyClipOrder <> 0",
                params![INVALID_STICKY + 1.0],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let groups = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM Main WHERE COALESCE(bIsGroup, 0) = 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let db_size_bytes = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);

        DbStats {
            total_clips,
            sticky_clips,
            groups,
            db_size_bytes,
        }
    }
}

pub fn decode_utf16_bytes(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 {
        return None;
    }
    let mut u16s = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let v = u16::from_le_bytes([chunk[0], chunk[1]]);
        if v == 0 {
            break;
        }
        u16s.push(v);
    }
    Some(String::from_utf16_lossy(&u16s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_ditto_schema() {
        let tmp = std::env::temp_dir().join("ditto_rs_unit_test.db");
        let _ = fs::remove_file(&tmp);
        let mut db = DittoDb::open(&tmp).expect("open db");

        let utf16: Vec<u8> = "Hello Ditto-RS\0"
            .encode_utf16()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        let crc = crc32fast::hash(&utf16);
        let id = db
            .add_clip(
                "Hello Ditto-RS",
                crc,
                &[ClipFormatBlob {
                    format_name: "CF_UNICODETEXT".to_string(),
                    data: utf16,
                }],
                100,
            )
            .expect("insert clip");
        assert!(id > 0);

        let clips = db.query_clips("Ditto", -1, 50).expect("query");
        assert_eq!(clips.len(), 1);
        assert_eq!(db.get_full_text(id), "Hello Ditto-RS");

        assert!(db.toggle_sticky(id).expect("sticky on"));
        let clips2 = db.query_clips("", -1, 50).expect("query2");
        assert!(clips2[0].is_sticky());

        let _ = fs::remove_file(&tmp);
    }
}
