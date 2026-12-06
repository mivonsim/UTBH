//! Loader test package — baca `suites/**/**.utbh` (TOML) saat runtime.
//!
//! Data-driven: tambah test = tambah file, tanpa rebuild binary.

use crate::testdef::TestDef;
use std::path::{Path, PathBuf};

pub fn load_test_file(path: &Path) -> Result<TestDef, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let def: TestDef = toml::from_str(&text).map_err(|e| format!("{}: {}", path.display(), e))?;
    validate_def(&def).map_err(|e| format!("{}: {}", path.display(), e))?;
    Ok(def)
}

/// Validasi isi test definition sebelum dipakai engine.
///
/// Menolak konfigurasi yang bisa membuat test PASS tanpa benar-benar diuji
/// atau menghasilkan nama file hasil yang tidak aman.
pub fn validate_def(def: &TestDef) -> Result<(), String> {
    let name = def.test.name.trim();
    if name.is_empty() {
        return Err("test.name wajib diisi".into());
    }
    // Karakter bebas diizinkan untuk nama test (termasuk spasi dan Unicode).
    // Keamanan path dijamin oleh safe_path_component() pada saat menulis file.
    if def.test.category.trim().is_empty() {
        return Err(format!("test {}: category wajib diisi", name));
    }
    if def.input.elements == 0 {
        return Err(format!("test {}: input.elements harus > 0", name));
    }
    // Batas ukuran input untuk mencegah DoS via alokasi memori tak terbatas.
    const MAX_ELEMENTS: usize = 1 << 24; // 16 juta elemen
    if def.input.elements > MAX_ELEMENTS {
        return Err(format!(
            "test {}: input.elements {} melebihi batas maksimal {}",
            name, def.input.elements, MAX_ELEMENTS
        ));
    }
    match def.input.dtype.as_str() {
        "f32" | "u64" | "i64" => {}
        other => {
            return Err(format!(
                "test {}: input.type '{}' tidak didukung (f32/u64/i64)",
                name, other
            ));
        }
    }
    // parallel_sum dengan f32 dan mode exact akan menghasilkan false positive
    // karena floating-point non-asosiatif. Wajib pakai mode approx.
    if def.operation.op.as_str() == "parallel_sum"
        && def.input.dtype == "f32"
        && def.validation.mode == "exact"
    {
        return Err(format!(
            "test {}: parallel_sum dengan tipe f32 harus pakai validation.mode = \"approx\" (floating-point non-asosiatif)",
            name
        ));
    }
    // Engine tetap mendukung `none` untuk pemanggil programatik, tetapi
    // definisi suite wajib divalidasi (AGENTS.md aturan #6).
    match def.validation.mode.as_str() {
        "exact" | "approx" => {}
        other => {
            return Err(format!(
                "test {}: validation.mode '{}' tidak diizinkan (pakai exact/approx)",
                name, other
            ));
        }
    }
    if let Some(tol) = def.validation.tolerance {
        if !tol.is_finite() || tol < 0.0 {
            return Err(format!(
                "test {}: validation.tolerance harus finite dan >= 0",
                name
            ));
        }
    }
    if def.benchmark.iterations == 0 {
        return Err(format!("test {}: benchmark.iterations harus > 0", name));
    }
    Ok(())
}

fn collect_test_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {}", dir.display(), e))?;
        let path = entry.path();
        if path.is_dir() {
            collect_test_files(&path, out)?;
        } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            // manifest bukan test definition
            if name.starts_with("manifest.") {
                continue;
            }
            if name.ends_with(".utbh") || name.ends_with(".toml") {
                out.push(path);
            }
        }
    }
    Ok(())
}

pub fn list_suites(root: &Path) -> Result<Vec<String>, String> {
    let mut suites = Vec::new();
    let entries = std::fs::read_dir(root).map_err(|e| format!("{}: {}", root.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {}", root.display(), e))?;
        if entry.path().is_dir() {
            if let Some(name) = entry.file_name().to_str() {
                suites.push(name.to_string());
            }
        }
    }
    suites.sort();
    Ok(suites)
}

/// `suite == "all" | "universal"` → semua suite.
pub fn load_suite(root: &Path, suite: &str) -> Result<Vec<TestDef>, String> {
    if suite == "all" || suite == "universal" {
        return load_all(root);
    }
    let dir = root.join(suite);
    if !dir.is_dir() {
        let available = list_suites(root)?.join(", ");
        return Err(format!(
            "suite '{}' tidak ditemukan di {} (tersedia: {})",
            suite,
            root.display(),
            available
        ));
    }
    let mut files = Vec::new();
    collect_test_files(&dir, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(format!("suite '{}' tidak berisi test *.utbh", suite));
    }
    files.iter().map(|f| load_test_file(f)).collect()
}

pub fn load_all(root: &Path) -> Result<Vec<TestDef>, String> {
    let mut all = Vec::new();
    for suite in list_suites(root)? {
        all.extend(load_suite(root, &suite)?);
    }
    if all.is_empty() {
        return Err(format!("tidak ada test di {}", root.display()));
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_suite_lists_available() {
        let dir = std::env::temp_dir().join(format!("utbh-loader-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("cpu")).unwrap();
        let err = load_suite(&dir, "gpu").unwrap_err();
        assert!(err.contains("tersedia: cpu"), "err = {}", err);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn base() -> TestDef {
        toml::from_str(
            r#"
[test]
name = "ok_test"
category = "cpu"
[input]
elements = 8
type = "f32"
[operation]
op = "add"
[validation]
mode = "exact"
"#,
        )
        .unwrap()
    }

    #[test]
    fn accepts_valid_definition() {
        assert!(validate_def(&base()).is_ok());
    }

    #[test]
    fn rejects_zero_elements() {
        let mut d = base();
        d.input.elements = 0;
        assert!(validate_def(&d).unwrap_err().contains("elements"));
    }

    #[test]
    fn rejects_unknown_dtype() {
        let mut d = base();
        d.input.dtype = "f16".into();
        assert!(validate_def(&d).unwrap_err().contains("input.type"));
    }

    #[test]
    fn rejects_unknown_validation_mode() {
        let mut d = base();
        d.validation.mode = "approximate".into();
        assert!(validate_def(&d).unwrap_err().contains("validation.mode"));
    }

    #[test]
    fn rejects_unvalidated_suite_test() {
        let mut d = base();
        d.validation.mode = "none".into();
        let err = validate_def(&d).unwrap_err();
        assert!(err.contains("validation.mode"), "err = {}", err);
    }

    #[test]
    fn accepts_spaces_and_unicode_in_test_name() {
        let mut d = base();
        d.test.name = "tess spasi dan unicode →".into();
        assert!(
            validate_def(&d).is_ok(),
            "nama test dengan spasi dan Unicode harus diterima"
        );
    }

    #[test]
    fn rejects_zero_benchmark_iterations() {
        let mut d = base();
        d.benchmark.iterations = 0;
        assert!(validate_def(&d).unwrap_err().contains("iterations"));
    }

    #[test]
    fn rejects_parallel_sum_f32_exact() {
        let mut d = base();
        d.operation.op = "parallel_sum".into();
        d.input.dtype = "f32".into();
        d.validation.mode = "exact".into();
        assert!(
            validate_def(&d).unwrap_err().contains("parallel_sum"),
            "parallel_sum f32 exact harus ditolak"
        );
    }

    #[test]
    fn accepts_parallel_sum_f32_approx() {
        let mut d = base();
        d.operation.op = "parallel_sum".into();
        d.input.dtype = "f32".into();
        d.validation.mode = "approx".into();
        assert!(
            validate_def(&d).is_ok(),
            "parallel_sum f32 approx harus diterima"
        );
    }

    #[test]
    fn accepts_parallel_sum_u64_exact() {
        let mut d = base();
        d.operation.op = "parallel_sum".into();
        d.input.dtype = "u64".into();
        d.validation.mode = "exact".into();
        assert!(
            validate_def(&d).is_ok(),
            "parallel_sum u64 exact harus diterima"
        );
    }

    #[test]
    fn load_repo_suites_if_present() {
        // Dijalankan dari workspace root saat `cargo test`.
        let root = Path::new("suites");
        if root.is_dir() {
            let defs = load_all(root).expect("suites repo valid");
            assert!(!defs.is_empty());
            for d in defs {
                assert!(
                    !d.validation.mode.is_empty(),
                    "{} tanpa validation",
                    d.test.name
                );
            }
        }
    }
}
