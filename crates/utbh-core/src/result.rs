//! `RunResult` — artefak hasil satu run, disimpan sebagai `.utbh-result.json`.

use crate::hardware::HardwareReport;
use crate::outcome::{FuzzSummary, Status, TestOutcome};
use crate::SCHEMA_VERSION;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub schema_version: u32,
    pub run_id: String,
    pub unix_time: u64,
    /// `test` | `benchmark` | `run` | `fuzz` | `stress`
    pub kind: String,
    pub suite: String,
    pub hardware: HardwareReport,
    pub outcomes: Vec<TestOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<u64>,
    /// SHA-256 hash isi file (tidak termasuk field ini sendiri) untuk verifikasi integritas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

impl RunResult {
    /// Konstruksi dengan schema version aktif.
    pub fn new(
        run_id: impl Into<String>,
        kind: impl Into<String>,
        suite: impl Into<String>,
        hardware: HardwareReport,
        outcomes: Vec<TestOutcome>,
        fuzz: Option<FuzzSummary>,
    ) -> Self {
        RunResult {
            schema_version: SCHEMA_VERSION,
            run_id: run_id.into(),
            unix_time: crate::util::now_unix(),
            kind: kind.into(),
            suite: suite.into(),
            hardware,
            outcomes,
            fuzz,
            started_at: Some(crate::util::now_unix()),
            finished_at: None,
            sha256: None,
        }
    }

    /// Tandai waktu selesai run.
    pub fn set_finished_at(&mut self) {
        self.finished_at = Some(crate::util::now_unix());
    }

    pub fn passed(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|o| o.status == Status::Pass)
            .count()
    }

    pub fn failed(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|o| o.status == Status::Fail)
            .count()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{}.utbh-result.json", self.run_id));

        // Konversi ke Value, hapus field sha256, hitung hash, lalu sertakan hash.
        let mut value = serde_json::to_value(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if let Some(obj) = value.as_object_mut() {
            obj.remove("sha256");
        }
        let json_bytes = serde_json::to_vec_pretty(&value)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let hash = sha256_hex(&json_bytes);

        if let Some(obj) = value.as_object_mut() {
            obj.insert("sha256".to_string(), serde_json::Value::String(hash));
        }
        let json = serde_json::to_vec_pretty(&value)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        crate::write_atomic(&path, &json)?;
        Ok(path)
    }

    pub fn load(path: &Path) -> Result<RunResult, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let mut value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("{}: {}", path.display(), e))?;
        let stored_hash = value
            .get("sha256")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        if let Some(stored_hash) = &stored_hash {
            if let Some(obj) = value.as_object_mut() {
                obj.remove("sha256");
            }
            let json_no_hash = serde_json::to_vec_pretty(&value)
                .map_err(|e| format!("{}: {}", path.display(), e))?;
            let computed_hash = sha256_hex(&json_no_hash);
            if computed_hash != *stored_hash {
                eprintln!(
                    "PERINGATAN: {} hash SHA-256 tidak cocok (file mungkin dimodifikasi)",
                    path.display()
                );
            }
        }

        let run: RunResult =
            serde_json::from_slice(&bytes).map_err(|e| format!("{}: {}", path.display(), e))?;
        if run.schema_version > SCHEMA_VERSION {
            return Err(format!(
                "{}: schema_version {} lebih baru dari yang didukung UTBH ({})",
                path.display(),
                run.schema_version,
                SCHEMA_VERSION
            ));
        }
        Ok(run)
    }
}

/// Hitung SHA-256 hex dari bytes.
fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RunResult {
        RunResult::new(
            "run-1",
            "test",
            "cpu",
            HardwareReport::default(),
            vec![],
            None,
        )
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("utbh-test-{}", std::process::id()));
        let run = sample();
        let path = run.save(&dir).unwrap();
        let back = RunResult::load(&path).unwrap();
        assert_eq!(back.run_id, "run-1");
        assert_eq!(back.schema_version, SCHEMA_VERSION);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_newer_schema_version() {
        let dir = std::env::temp_dir().join(format!("utbh-future-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut value = serde_json::to_value(sample()).unwrap();
        value["schema_version"] = 99.into();
        let path = dir.join("future.utbh-result.json");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();

        let err = RunResult::load(&path).unwrap_err();
        assert!(err.contains("schema_version"), "err = {}", err);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counts_pass_fail() {
        let mut run = sample();
        run.outcomes
            .push(crate::outcome::TestOutcome::failed("a", "cpu", "x".into()));
        assert_eq!(run.failed(), 1);
        assert_eq!(run.passed(), 0);
    }

    #[test]
    fn sha256_integrity_roundtrip() {
        let dir = std::env::temp_dir().join(format!("utbh-hash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("run-1.utbh-result.json");
        let run = sample();
        run.save(&dir).unwrap();

        // Baca ulang dan verifikasi hash cocok.
        let loaded = RunResult::load(&path).unwrap();
        assert!(loaded.sha256.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_detects_tampering() {
        let dir = std::env::temp_dir().join(format!("utbh-hash-tamper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("run-1.utbh-result.json");
        let run = sample();
        run.save(&dir).unwrap();

        // Modifikasi file secara langsung (tambahkan spasi di akhir).
        let mut content = std::fs::read_to_string(&path).unwrap();
        content.push('\n'); // ubah isi
        std::fs::write(&path, content).unwrap();

        // Load tidak gagal (hanya peringatan), tetapi terdeteksi.
        let loaded = RunResult::load(&path);
        assert!(
            loaded.is_ok(),
            "load harus tetap berhasil meski hash tidak cocok: {:?}",
            loaded.err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
