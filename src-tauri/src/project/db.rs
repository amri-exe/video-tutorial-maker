//! Database SQLite satu proyek.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult, ErrorCode};

use super::now_ms;

pub const FILE_NAME: &str = "proyek.db";

const SCHEMA_V1: &str = "
CREATE TABLE proyek (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    nama    TEXT NOT NULL,
    dibuat  INTEGER NOT NULL
);
CREATE TABLE langkah (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    urutan      INTEGER NOT NULL,
    naskah      TEXT NOT NULL DEFAULT '',
    teks_layar  TEXT NOT NULL DEFAULT '',
    dibuat      INTEGER NOT NULL,
    diubah      INTEGER NOT NULL
);
CREATE TABLE narasi (
    langkah_id   INTEGER PRIMARY KEY REFERENCES langkah(id) ON DELETE CASCADE,
    penyedia     TEXT NOT NULL,
    sidik        TEXT NOT NULL,
    berkas       TEXT NOT NULL,
    durasi_ms    INTEGER NOT NULL,
    waktu_huruf  TEXT,
    dibuat       INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

impl From<rusqlite::Error> for AppError {
    fn from(_: rusqlite::Error) -> Self {
        // Pesan SQLite bisa memuat isi naskah, jadi tidak ikut dikirim.
        AppError::with_detail(ErrorCode::Io, "database")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRow {
    pub id: i64,
    pub script: String,
    pub screen_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrationRow {
    pub provider: String,
    pub fingerprint: String,
    /// Nama berkas di folder `narasi/` proyek.
    pub file: String,
    pub duration_ms: u64,
    /// JSON `Alignment`, bila penyedia memberi waktu per huruf.
    pub alignment: Option<String>,
}

pub struct Db {
    conn: Connection,
}

impl Db {
    /// Membuka database proyek di `dir`, dan membuat tabel bila belum ada.
    pub fn open(dir: &Path) -> AppResult<Self> {
        let conn = Connection::open(dir.join(FILE_NAME))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version == 0 {
            conn.execute_batch(&format!("BEGIN;{SCHEMA_V1}COMMIT;"))?;
        }
        Ok(Self { conn })
    }

    pub fn init_project(&self, name: &str, created_at: i64) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO proyek (id, nama, dibuat) VALUES (1, ?1, ?2)",
            params![name, created_at],
        )?;
        Ok(())
    }

    /// Nama dan waktu dibuat.
    pub fn project(&self) -> AppResult<(String, i64)> {
        Ok(self
            .conn
            .query_row("SELECT nama, dibuat FROM proyek WHERE id = 1", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?)
    }

    pub fn step_count(&self) -> AppResult<u32> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM langkah", [], |row| row.get(0))?)
    }

    /// Semua langkah menurut urutan.
    pub fn steps(&self) -> AppResult<Vec<StepRow>> {
        let mut statement = self
            .conn
            .prepare("SELECT id, naskah, teks_layar FROM langkah ORDER BY urutan, id")?;
        let rows = statement.query_map([], |row| {
            Ok(StepRow {
                id: row.get(0)?,
                script: row.get(1)?,
                screen_text: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Menambah langkah di akhir, lalu mengembalikan id-nya.
    pub fn add_step(&self, script: &str, screen_text: &str) -> AppResult<i64> {
        let now = now_ms();
        self.conn.execute(
            "INSERT INTO langkah (urutan, naskah, teks_layar, dibuat, diubah)
             VALUES ((SELECT COALESCE(MAX(urutan), 0) + 1 FROM langkah), ?1, ?2, ?3, ?3)",
            params![script, screen_text, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_step(&self, id: i64, script: &str, screen_text: &str) -> AppResult<()> {
        let changed = self.conn.execute(
            "UPDATE langkah SET naskah = ?2, teks_layar = ?3, diubah = ?4 WHERE id = ?1",
            params![id, script, screen_text, now_ms()],
        )?;
        require_step(changed)
    }

    /// Menghapus langkah beserta baris narasinya.
    pub fn delete_step(&self, id: i64) -> AppResult<()> {
        let changed = self
            .conn
            .execute("DELETE FROM langkah WHERE id = ?1", params![id])?;
        require_step(changed)
    }

    /// Menukar posisi langkah dengan tetangganya. Di ujung daftar tidak
    /// terjadi apa-apa.
    pub fn move_step(&mut self, id: i64, up: bool) -> AppResult<()> {
        let ids: Vec<i64> = self.steps()?.into_iter().map(|step| step.id).collect();
        let Some(index) = ids.iter().position(|&other| other == id) else {
            return Err(AppError::invalid_field("step"));
        };
        let target = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        };
        let Some(target) = target.filter(|&t| t < ids.len()) else {
            return Ok(());
        };
        let mut order = ids;
        order.swap(index, target);

        // Urutan ditulis ulang 1..n, supaya nilai yang kembar tidak mungkin ada.
        let transaction = self.conn.transaction()?;
        for (position, step_id) in order.iter().enumerate() {
            transaction.execute(
                "UPDATE langkah SET urutan = ?2 WHERE id = ?1",
                params![step_id, position as i64 + 1],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn narration(&self, step_id: i64) -> AppResult<Option<NarrationRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT penyedia, sidik, berkas, durasi_ms, waktu_huruf
                 FROM narasi WHERE langkah_id = ?1",
                params![step_id],
                |row| {
                    Ok(NarrationRow {
                        provider: row.get(0)?,
                        fingerprint: row.get(1)?,
                        file: row.get(2)?,
                        duration_ms: row.get::<_, i64>(3)?.max(0) as u64,
                        alignment: row.get(4)?,
                    })
                },
            )
            .optional()?)
    }

    /// Menyimpan narasi langkah, mengganti yang lama bila ada.
    pub fn set_narration(&self, step_id: i64, narration: &NarrationRow) -> AppResult<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO narasi
             (langkah_id, penyedia, sidik, berkas, durasi_ms, waktu_huruf, dibuat)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                step_id,
                narration.provider,
                narration.fingerprint,
                narration.file,
                narration.duration_ms as i64,
                narration.alignment,
                now_ms()
            ],
        )?;
        Ok(())
    }
}

fn require_step(changed: usize) -> AppResult<()> {
    if changed == 0 {
        Err(AppError::invalid_field("step"))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (tempfile::TempDir, Db) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        db.init_project("Uji", 1).unwrap();
        (dir, db)
    }

    fn scripts(db: &Db) -> Vec<String> {
        db.steps().unwrap().into_iter().map(|s| s.script).collect()
    }

    #[test]
    fn reopening_keeps_data() {
        let (dir, db) = open();
        db.add_step("Satu", "Judul").unwrap();
        drop(db);
        let db = Db::open(dir.path()).unwrap();
        assert_eq!(db.project().unwrap(), ("Uji".to_string(), 1));
        assert_eq!(db.step_count().unwrap(), 1);
        assert_eq!(db.steps().unwrap()[0].screen_text, "Judul");
    }

    #[test]
    fn add_update_delete() {
        let (_dir, db) = open();
        let a = db.add_step("A", "").unwrap();
        let b = db.add_step("B", "").unwrap();
        db.update_step(a, "A2", "Teks").unwrap();
        assert_eq!(scripts(&db), ["A2", "B"]);
        db.delete_step(a).unwrap();
        assert_eq!(scripts(&db), ["B"]);
        assert_eq!(
            db.delete_step(a).unwrap_err(),
            AppError::invalid_field("step")
        );
        assert_eq!(
            db.update_step(a, "x", "").unwrap_err(),
            AppError::invalid_field("step")
        );
        // Langkah baru setelah penghapusan tetap masuk di akhir.
        db.add_step("C", "").unwrap();
        assert_eq!(scripts(&db), ["B", "C"]);
        let _ = b;
    }

    #[test]
    fn move_swaps_with_neighbour() {
        let (_dir, mut db) = open();
        let a = db.add_step("A", "").unwrap();
        db.add_step("B", "").unwrap();
        let c = db.add_step("C", "").unwrap();
        db.move_step(c, true).unwrap();
        assert_eq!(scripts(&db), ["A", "C", "B"]);
        db.move_step(a, false).unwrap();
        assert_eq!(scripts(&db), ["C", "A", "B"]);
        // Di ujung daftar: tidak berubah.
        db.move_step(c, true).unwrap();
        assert_eq!(scripts(&db), ["C", "A", "B"]);
        assert!(db.move_step(999, true).is_err());
    }

    #[test]
    fn narration_follows_its_step() {
        let (_dir, db) = open();
        let id = db.add_step("A", "").unwrap();
        assert_eq!(db.narration(id).unwrap(), None);
        let mut row = NarrationRow {
            provider: "elevenlabs".into(),
            fingerprint: "abc".into(),
            file: "langkah-1-abc.mp3".into(),
            duration_ms: 1200,
            alignment: None,
        };
        db.set_narration(id, &row).unwrap();
        row.fingerprint = "def".into();
        db.set_narration(id, &row).unwrap();
        assert_eq!(db.narration(id).unwrap(), Some(row));
        db.delete_step(id).unwrap();
        assert_eq!(db.narration(id).unwrap(), None);
    }
}
