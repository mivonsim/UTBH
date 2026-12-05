//! Profil run — muat parameter dari `configs/*.json`.
//!
//! Profil = preset parameter CLI (suite, iterasi, fuzz/stress). Bukan test
//! definition — test tetap data-driven di `suites/`.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Batas ukuran file profil JSON untuk mencegah DoS via alokasi memori tak terbatas.
const MAX_PROFILE_SIZE: u64 = 1 << 20; // 1 MiB

/// Nama suite yang aman (tidak boleh mengandung path traversal).
fn is_safe_suite_name(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('/')
        && !s.contains('\\')
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// Profil run. Semua field opsional — yang tidak diisi pakai default CLI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Daftar suite, atau `["universal"]`.
    #[serde(default)]
    pub suites: Vec<String>,
    #[serde(default)]
    pub iterations: Option<u32>,
    #[serde(default)]
    pub warmup: Option<u32>,
    #[serde(default)]
    pub fuzz_iterations: Option<usize>,
    #[serde(default)]
    pub stress_iterations: Option<usize>,
    #[serde(default)]
    pub stress_window: Option<usize>,
}

impl Profile {
    pub fn load(path: &Path) -> Result<Profile, String> {
        let metadata = std::fs::metadata(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        if metadata.len() > MAX_PROFILE_SIZE {
            return Err(format!(
                "profil '{}': ukuran {} byte melebihi batas maksimal {} byte",
                path.display(),
                metadata.len(),
                MAX_PROFILE_SIZE
            ));
        }
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))
    }

    /// Validasi nilai yang harus positif dan nama suite aman.
    pub fn validate(&self) -> Result<(), String> {
        if self.suites.iter().any(|s| s.trim().is_empty()) {
            return Err(format!(
                "profil '{}': suites tidak boleh berisi nama kosong",
                self.name
            ));
        }
        if self.suites.iter().any(|s| !is_safe_suite_name(s)) {
            return Err(format!(
                "profil '{}': nama suite '{}' tidak aman (tidak boleh mengandung /, \\, .., atau karakter non-alfanumerik)",
                self.name,
                self.suites.iter().find(|s| !is_safe_suite_name(s)).map(|s| s.as_str()).unwrap_or("")
            ));
        }
        if let Some(0) = self.iterations {
            return Err(format!("profil '{}': iterations harus > 0", self.name));
        }
        if let Some(0) = self.fuzz_iterations {
            return Err(format!("profil '{}': fuzz_iterations harus > 0", self.name));
        }
        if let Some(0) = self.stress_iterations {
            return Err(format!(
                "profil '{}': stress_iterations harus > 0",
                self.name
            ));
        }
        if let Some(0) = self.stress_window {
            return Err(format!("profil '{}': stress_window harus > 0", self.name));
        }
        Ok(())
    }

    /// Resolusi suite: flag eksplisit > semua suite profil > `["universal"]`.
    ///
    /// `flag == None` → semua suite dalam profil (atau `universal` kalau
    /// tanpa profil).
    pub fn resolve_suite_opt(prof: Option<&Profile>, flag: Option<&str>) -> Vec<String> {
        if let Some(s) = flag {
            return vec![s.to_string()];
        }
        match prof {
            Some(p) if !p.suites.is_empty() => p.suites.clone(),
            _ => vec!["universal".to_string()],
        }
    }

    /// Resolusi nilai numerik: flag eksplisit > profil > default.
    pub fn resolve<T: Copy>(flag: Option<T>, from_profile: Option<T>, default: T) -> T {
        flag.or(from_profile).unwrap_or(default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_repo_configs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs");
        if !root.is_dir() {
            return;
        }
        let mut found = 0;
        for entry in std::fs::read_dir(&root).unwrap().flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                let prof = Profile::load(&p).unwrap_or_else(|e| panic!("{}", e));
                assert!(!prof.name.is_empty(), "{:?} tanpa name", p);
                assert!(prof.validate().is_ok(), "{:?}", p);
                found += 1;
            }
        }
        assert!(found >= 3, "minimal quick/full/ci, dapat {}", found);
    }

    #[test]
    fn allows_zero_warmup() {
        let p = Profile {
            name: "x".into(),
            warmup: Some(0),
            ..Default::default()
        };
        assert!(
            p.validate().is_ok(),
            "warmup 0 sah dan dipakai test integrasi CLI"
        );
    }

    #[test]
    fn rejects_zero_values() {
        let p = Profile {
            name: "x".into(),
            iterations: Some(0),
            ..Default::default()
        };
        assert!(p.validate().is_err());
    }

    #[test]
    fn rejects_empty_suite_name() {
        let p = Profile {
            name: "x".into(),
            suites: vec!["cpu".into(), "  ".into()],
            ..Default::default()
        };
        assert!(p.validate().is_err());
    }

    #[test]
    fn resolve_suite_prefers_flag_then_all_profile_suites() {
        let p = Profile {
            suites: vec!["cpu".into(), "gpu".into()],
            ..Default::default()
        };
        // Flag menang.
        assert_eq!(
            Profile::resolve_suite_opt(Some(&p), Some("memory")),
            vec!["memory"]
        );
        // Tanpa flag → semua suite profil.
        assert_eq!(
            Profile::resolve_suite_opt(Some(&p), None),
            vec!["cpu", "gpu"]
        );
        // Tanpa profil → universal.
        assert_eq!(Profile::resolve_suite_opt(None, None), vec!["universal"]);
        // Profil kosong → universal.
        assert_eq!(
            Profile::resolve_suite_opt(Some(&Profile::default()), None),
            vec!["universal"]
        );
    }
}
