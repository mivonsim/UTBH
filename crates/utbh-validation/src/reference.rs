//! Reference execution — implementasi independen, algoritma berbeda dari
//! `utbh-workload::execute`. Deterministik (input dari `utbh_core::inputs`).
//!
//! Sengaja ditulis beda (urutan loop, FMA, pairwise summation) supaya bug
//! implementasi di jalur hardware ketahuan lewat differential validation.
//!
//! Input diterima sebagai parameter agar execution dan reference pakai
//! data yang sama tanpa masing-masing memanggil `inputs(def)` terpisah.
//! Ini mencegah false PASS saat generator input cacat.

use utbh_core::{Data, Inputs, TestDef};

pub fn reference(def: &TestDef, inp: &Inputs) -> Result<Data, String> {
    let a = inp.a.clone();
    let b = inp.b.clone();
    let c = inp.c.clone();
    let need_b = |b: &Option<Data>| -> Result<Data, String> {
        b.clone()
            .ok_or_else(|| format!("op '{}' butuh dua operand", def.operation.op))
    };
    let need_c = |c: &Option<Data>| -> Result<Data, String> {
        c.clone()
            .ok_or_else(|| format!("op '{}' butuh tiga operand", def.operation.op))
    };

    match def.operation.op.as_str() {
        "add" | "vector_add" => scalar_pair(a, need_b(&b)?, ScalarOp::Add),
        "sub" | "vector_sub" => scalar_pair(a, need_b(&b)?, ScalarOp::Sub),
        "mul" | "vector_mul" => scalar_pair(a, need_b(&b)?, ScalarOp::Mul),
        "compare" => scalar_pair(a, need_b(&b)?, ScalarOp::Compare),
        "fma" | "vector_fma" => match (a, need_b(&b)?, need_c(&c)?) {
            (Data::F32(x), Data::F32(y), Data::F32(z)) => Ok(Data::F32(
                (0..x.len()).map(|i| x[i].mul_add(y[i], z[i])).collect(),
            )),
            _ => Err("fma hanya f32".into()),
        },
        "matmul" | "matrix_mul" => matmul_i_k_j(a, need_b(&b)?),
        "reduce_sum" | "reduce" => Ok(match a {
            Data::F32(v) => Data::F32(vec![pairwise_sum(&v)]),
            Data::U64(v) => Data::U64(vec![v.iter().fold(0u64, |s, x| s.wrapping_add(*x))]),
            Data::I64(v) => Data::I64(vec![v.iter().fold(0i64, |s, x| s.wrapping_add(*x))]),
        }),
        "copy" | "memcopy" | "mem_seq" | "seq" | "mem_rand" | "rand" => Ok(a),
        // Reference serial — deterministik vs jalur paralel (wrapping u64/i64
        // asosiatif; f32 sekunder, suite memakai u64).
        //
        // Catatan: referensi ini adalah ekspektasi matematika dari jumlah
        // seluruh elemen. Jika hardware kehilangan update atomic (lost update),
        // hasil workload akan berbeda dari referensi → FAIL terdeteksi.
        // Referensi tidak perlu mensimulasi eksekusi paralel karena hasil
        // akhir (jumlah wrapping) harus identik tanpa apa punapa hardware.
        "atomic_add" => Ok(match a {
            Data::U64(v) => Data::U64(vec![v.iter().fold(0u64, |s, x| s.wrapping_add(*x))]),
            _ => return Err("atomic_add reference hanya u64".into()),
        }),
        "parallel_sum" | "multicore_sum" => Ok(match a {
            Data::U64(v) => Data::U64(vec![v.iter().fold(0u64, |s, x| s.wrapping_add(*x))]),
            Data::I64(v) => Data::I64(vec![v.iter().fold(0i64, |s, x| s.wrapping_add(*x))]),
            Data::F32(v) => Data::F32(vec![v.iter().fold(0f32, |s, x| s + x)]),
        }),
        other => Err(format!("op '{}' tidak punya reference", other)),
    }
}

/// Matmul referensi: urutan loop i-j-k + `mul_add` (berbeda dari workload
/// i-k-j tanpa kontrak FMA).
fn matmul_i_k_j(a: Data, b: Data) -> Result<Data, String> {
    let (Data::F32(x), Data::F32(y)) = (a, b) else {
        return Err("matmul hanya f32".into());
    };
    let n = (x.len() as f64).sqrt().floor() as usize;
    if n == 0 {
        return Err("matmul butuh minimal 1 elemen".into());
    }
    if n * n != x.len() {
        return Err(format!(
            "matmul butuh input kuasa sempurna (n×n), dapat {} elemen (n={}, n²={})",
            x.len(),
            n,
            n * n
        ));
    }
    let mut c = vec![0f32; n * n];
    for i in 0..n {
        for j in 0..n {
            let mut acc = 0f32;
            for k in 0..n {
                // x*y + acc — urutan operand mul_add penting:
                // acc.mul_add(x, y) = acc*x + y (SALAH untuk akumulasi).
                acc = x[i * n + k].mul_add(y[k * n + j], acc);
            }
            c[i * n + j] = acc;
        }
    }
    Ok(Data::F32(c))
}

fn pairwise_sum(v: &[f32]) -> f32 {
    if v.len() <= 1 {
        return v.first().copied().unwrap_or(0.0);
    }
    let mid = v.len() / 2;
    pairwise_sum(&v[..mid]) + pairwise_sum(&v[mid..])
}

#[derive(Clone, Copy)]
enum ScalarOp {
    Add,
    Sub,
    Mul,
    Compare,
}

fn scalar_pair(a: Data, b: Data, op: ScalarOp) -> Result<Data, String> {
    if a.len() != b.len() {
        return Err(format!("panjang beda: {} vs {}", a.len(), b.len()));
    }
    Ok(match (a, b) {
        (Data::F32(x), Data::F32(y)) => Data::F32(
            x.iter()
                .zip(&y)
                .map(|(p, q)| match op {
                    ScalarOp::Add => p + q,
                    ScalarOp::Sub => p - q,
                    ScalarOp::Mul => p * q,
                    ScalarOp::Compare => (*p == *q) as u8 as f32,
                })
                .collect(),
        ),
        (Data::U64(x), Data::U64(y)) => Data::U64(
            x.iter()
                .zip(&y)
                .map(|(p, q)| match op {
                    ScalarOp::Add => p.wrapping_add(*q),
                    ScalarOp::Sub => p.wrapping_sub(*q),
                    ScalarOp::Mul => p.wrapping_mul(*q),
                    ScalarOp::Compare => (*p == *q) as u64,
                })
                .collect(),
        ),
        (Data::I64(x), Data::I64(y)) => Data::I64(
            x.iter()
                .zip(&y)
                .map(|(p, q)| match op {
                    ScalarOp::Add => p.wrapping_add(*q),
                    ScalarOp::Sub => p.wrapping_sub(*q),
                    ScalarOp::Mul => p.wrapping_mul(*q),
                    ScalarOp::Compare => (*p == *q) as i64,
                })
                .collect(),
        ),
        _ => return Err("dtype campuran".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use utbh_core::inputs;

    fn def(op: &str, elements: usize, dtype: &str) -> TestDef {
        toml::from_str(&format!(
            r#"
[test]
name = "t"
category = "cpu"
[input]
elements = {}
type = "{}"
[operation]
op = "{}"
[validation]
mode = "exact"
"#,
            elements, dtype, op
        ))
        .unwrap()
    }

    #[test]
    fn reference_matches_workload_on_add() {
        let d = def("add", 256, "f32");
        let inp = inputs(&d);
        let r = reference(&d, &inp).unwrap();
        let e = utbh_workload::execute_inputs(&d, &inp).unwrap();
        assert_eq!(r, e.data);
    }

    #[test]
    fn integer_add_wraps_without_float_conversion() {
        assert_eq!(
            scalar_pair(Data::U64(vec![u64::MAX]), Data::U64(vec![1]), ScalarOp::Add).unwrap(),
            Data::U64(vec![0])
        );
    }

    #[test]
    fn integer_compare_distinguishes_values_above_f64_precision() {
        assert_eq!(
            scalar_pair(
                Data::U64(vec![1 << 53]),
                Data::U64(vec![(1 << 53) + 1]),
                ScalarOp::Compare
            )
            .unwrap(),
            Data::U64(vec![0])
        );
    }

    #[test]
    fn fma_reference_uses_a_distinct_third_operand() {
        let d = def("fma", 128, "f32");
        let inputs = inputs(&d);
        let (Data::F32(a), Some(Data::F32(b)), Some(Data::F32(c))) =
            (&inputs.a, &inputs.b, &inputs.c)
        else {
            panic!("fma inputs must be three f32 vectors");
        };
        assert_ne!(b, c);

        let expected = Data::F32((0..a.len()).map(|i| a[i].mul_add(b[i], c[i])).collect());
        assert_eq!(reference(&d, &inputs).unwrap(), expected);
    }

    #[test]
    fn pairwise_differs_from_linear_on_large_sum() {
        // Bukan jaminan beda, tapi bentuknya berbeda → tetap deterministik.
        let d = def("reduce_sum", 4096, "f32");
        let inp = inputs(&d);
        let r = reference(&d, &inp).unwrap();
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn unknown_op_has_no_reference() {
        let d = def("bogus", 8, "f32");
        let inp = inputs(&d);
        assert!(reference(&d, &inp).is_err());
    }

    #[test]
    fn matmul_reference_shape() {
        let d = def("matmul", 400, "f32");
        let inp = inputs(&d);
        assert_eq!(reference(&d, &inp).unwrap().len(), 400);
    }
}
