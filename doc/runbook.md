# UTBH — Runbook Operasi Produksi

**Versi:** 1.0  
**Tanggal:** Sat Dec 05 2026

Dokumen ini adalah panduan operasi untuk menjalankan UTBH di lingkungan produksi (guest OS di dalam `mivon emu`).

---

## 1. Deployment

### 1.1 Build

UTBH harus dibangun di dalam guest OS (bukan di host):

```sh
# Di dalam guest OS
git clone https://github.com/mivonsim/UTBH
cd UTBH
cargo build --release
```

Binary dihasilkan di `target/release/utbh`.

### 1.2 Target Build

UTBH wajib compile untuk tiga target release:

| Target | Peran |
|--------|-------|
| `riscv64gc-unknown-linux-gnu` | ISA guest mivon emu (target utama) |
| `x86_64-unknown-linux-gnu` | Guest x86_64 dan development/CI |
| `aarch64-unknown-linux-gnu` | Guest ARM64 |

```sh
cargo check --workspace --target riscv64gc-unknown-linux-gnu
cargo check --workspace --target x86_64-unknown-linux-gnu
cargo check --workspace --target aarch64-unknown-linux-gnu
```

---

## 2. Menjalankan UTBH

### 2.1 Subcommand Utama

| Subcommand | Fungsi | Contoh |
|------------|--------|--------|
| `discover` | Deteksi hardware | `utbh discover` |
| `list` | Daftar suite + test | `utbh list` |
| `test` | Correctness (PASS/FAIL) | `utbh test cpu` |
| `benchmark` | Metrik performa | `utbh benchmark memory` |
| `run` | Test + benchmark | `utbh run universal` |
| `fuzz` | Random workload | `utbh fuzz soc --seed 1 --iterations 64` |
| `stress` | Beban berkelanjutan | `utbh stress cpu --iterations 100 --window 20` |
| `report` | Laporan gabungan | `utbh report` |
| `compare` | Bandingkan dua run | `utbh compare a.json b.json` |
| `trace` | Trace kasus FAIL | `utbh trace <run-id>` |

### 2.2 Profil

Profil adalah preset parameter di `configs/`:

| Profil | Deskripsi | Digunakan Untuk |
|--------|-----------|-----------------|
| `quick` | Smoke test, cepat | Perubahan kecil |
| `ci` | CI gate, deterministik | CI/CD pipeline |
| `full` | Semua suite, iterasi penuh | Rilis / perbandingan hardware |

```sh
utbh --profile configs/ci.json run
utbh --profile configs/full.json run universal
```

Flag eksplisit selalu menang atas profil:
```sh
utbh --profile configs/ci.json test cpu --iterations 10
```

---

## 3. Monitoring & Alerting

### 3.1 Log Terstruktur

UTBH menghasilkan log terstruktur (key=value) pada stderr. Contoh:

```
level=info msg=run_start run_id=1796473913-253787-3261343-0 kind=test suite=cpu
level=info msg=run_end run_id=1796473913-253787-3261343-0 kind=test suite=cpu pass=9 fail=0
```

Integrasikan dengan agent monitoring (Promtail, Fluentd, dll.) untuk parsing otomatis.

### 3.2 Exit Code

| Kode | Arti | Aksi |
|------|------|------|
| 0 | Sukses (semua PASS) | Tidak ada aksi |
| 1 | Test FAIL (correctness) | Investigasi hardware |
| 2 | Error konfigurasi | Perbaiki file suite/profil |
| 3 | Error I/O (disk, permission) | Perbaiki filesystem/permission |
| 4 | Error internal | Laporkan bug UTBH |

### 3.3 Alert Penting

- **Test FAIL:** Hardware mungkin rusak. Jalankan `utbh trace <run-id>` untuk diagnostik.
- **Latency degradation (>50% drift):** `utbh compare` akan melaporkan REGRESSIONS. Investigasi thermal throttling.
- **Disk penuh:** `utbh` akan gagal menulis hasil. Rotasi file di `results/`.

---

## 4. Troubleshooting

### 4.1 Test FAIL Berulang

1. Jalankan `utbh trace <run-id>` untuk lihat detail FAIL.
2. Periksa apakah FAIL konsisten di berbagai run (race condition vs bug hardware).
3. Jalankan `utbh fuzz <suite> --seed <seed>` untuk reproduksi.
4. Jika FAIL hanya pada operasi floating-point, pastikan validation.mode = `approx`.

### 4.2 Gagal Menulis Hasil

Pastikan direktori `results/` ada dan dapat ditulis:
```sh
mkdir -p results
chmod 755 results
```

### 4.3 Suite Tidak Ditemukan

Periksa nama suite dan keberadaan file `*.utbh`:
```sh
utbh list
```

### 4.4 Profil Tidak Valid

Periksa file JSON profil dan pastikan ukuran < 1 MiB:
```sh
cat configs/ci.json
```

---

## 5. Backup & Restore

### 5.1 Backup Hasil

File hasil ada di `results/`:
- `<run-id>.utbh-result.json` — hasil run
- `<run-id>.<test>.utbh-trace.json` — trace FAIL
- `.utbh-report.md` — laporan gabungan

Salin ke penyimpanan eksternal untuk audit jangka panjang.

### 5.2 Rotasi File Hasil

UTBH tidak memutar file hasil secara otomatis. Untuk produksi, tetapkan kebijakan rotasi (mis. simpan 30 hari terakhir) menggunakan `logrotate` atau skrip custom.

---

## 6. Keamanan

- UTBH berjalan sebagai CLI lokal di guest OS. Tidak ada autentikasi atau otorisasi jaringan.
- File hasil dapat berisi informasi hardware (model CPU, kapasitas memori). Jangan bagikan ke pihak yang tidak diizinkan.
- Profil JSON dan file suite dibaca dari disk. Pastikan hanya pengguna tepercaya yang dapat menulis file ini.

---

## 7. Kontak & Eskalasi

- Bug UTBH: buat issue di repository
- Bug hardware: laporan FAIL dengan trace ke tim hardware
- Gangguan infrastruktur: kontak tim platform