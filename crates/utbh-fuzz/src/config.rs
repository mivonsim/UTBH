//! Konfigurasi fuzz + pembatasan scope operasi per suite.

/// Batas maksimal iterasi fuzz untuk mencegah run yang berlangsung tak terbatas.
const MAX_ITERATIONS: usize = 10_000;

/// Konfigurasi fuzz run.
pub struct FuzzConfig {
    pub seed: u64,
    pub iterations: usize,
}

impl Default for FuzzConfig {
    fn default() -> Self {
        FuzzConfig {
            seed: 0x5EED,
            iterations: 64,
        }
    }
}

impl FuzzConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.iterations == 0 {
            return Err("iterations harus > 0".into());
        }
        if self.iterations > MAX_ITERATIONS {
            return Err(format!(
                "iterations {} melebihi batas maksimal {}",
                self.iterations, MAX_ITERATIONS
            ));
        }
        Ok(())
    }
}

/// Pool operasi penuh.
pub const OPS: &[&str] = &[
    "add",
    "sub",
    "mul",
    "fma",
    "matmul",
    "reduce_sum",
    "compare",
    "copy",
    "mem_seq",
    "mem_rand",
];

pub const DTYPES: &[&str] = &["f32", "u64", "i64"];

/// Kategori fuzz target → scope operasi (sesuai `utbh fuzz <suite>`).
pub fn scope(suite: &str) -> Vec<&'static str> {
    match suite {
        "cpu" | "cpu.*" => {
            vec![
                "add",
                "sub",
                "mul",
                "fma",
                "reduce_sum",
                "compare",
                "atomic_add",
                "parallel_sum",
            ]
        }
        "memory" | "cache" => vec!["copy", "mem_seq", "mem_rand", "reduce_sum", "parallel_sum"],
        "gpu" => vec!["add", "mul", "fma", "matmul"],
        "soc" | "interconnect" | "noc" => vec!["copy", "mem_seq", "mem_rand", "matmul"],
        _ => OPS.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_filters_ops() {
        let ops = scope("memory");
        assert!(ops.contains(&"mem_seq"));
        assert!(!ops.contains(&"matmul"));
    }

    #[test]
    fn default_config() {
        let c = FuzzConfig::default();
        assert_eq!(c.seed, 0x5EED);
        assert_eq!(c.iterations, 64);
    }

    #[test]
    fn validate_rejects_zero() {
        assert!(FuzzConfig {
            seed: 1,
            iterations: 0,
        }
        .validate()
        .is_err());
    }

    #[test]
    fn validate_rejects_too_many_iterations() {
        assert!(FuzzConfig {
            seed: 1,
            iterations: MAX_ITERATIONS + 1,
        }
        .validate()
        .is_err());
        assert!(FuzzConfig {
            seed: 1,
            iterations: MAX_ITERATIONS,
        }
        .validate()
        .is_ok());
    }
}
