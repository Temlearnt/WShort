# WShort — BUILD

Panduan membangun workspace dari source. Fokus dokumen ini pada **syarat lingkungan**
dan **batasan yang memaksa keputusan build** — bukan penjelasan arsitektur (lihat
[`ARCHITECTURE.md`](ARCHITECTURE.md)).

Pemetaan dokumen lain ada di [`00-INDEX.md`](00-INDEX.md). Aturan commit, tag, dan gate CI
ada di [`CONTRIBUTING.md`](CONTRIBUTING.md).

---

## 1. Toolchain

| Kebutuhan | Nilai | Catatan |
|---|---|---|
| Rust | stabil, `rust-version = "1.79"` di `Cargo.toml` | versi minimum workspace; versi runtime diuji di CI |
| Toolchain file | `rust-toolchain.toml` | sejajarkan toolchain lokal dengan CI |
| CMake | versi terbaru | |
| Visual Studio 2022 | workload C++ | |

`build.rs` V8 yang di-vendor membaca sejumlah variabel lingkungan (`CC`, `CXX`,
`AR`, `CCACHE`, `CLANG_BASE_PATH`, `GN`, `NINJA`, `OUT_DIR`, `RUSTY_V8_ARCHIVE`,
`RUSTY_V8_MIRROR`, `RUSTY_V8_SRC_BINDING_PATH`, `V8_FORCE_DEBUG`, `V8_FROM_SOURCE`,
`PYTHON`, dan turunannya). Lihat `vendor/v8/README.md` untuk arti tiap variabel.

---

## 2. Batasan: symlink `gn_root` lintas drive di Windows

V8 150.4.0 membuat *symlink* direktori `gn_root` di direktori target ketika
**sumber crate dan direktori target berada di drive berbeda**.

Di Windows, membuat *symlink* direktori butuh hak admin atau Developer Mode. Akibatnya,
checkout di `D:`/`E:`/`F:` dengan `CARGO_HOME` di `C:` gagal dengan:

```
os error 1314  ("A required privilege is not held by the client")
```

— meskipun arsip V8 prebuilt dipakai. Masalah yang sama dilacak upstream di
`denoland/rusty_v8#1563`.

### Keputusan: vendor `v8` ke dalam repo

1. Vendor crate ke `vendor/v8` (`Cargo.toml`, `build.rs`, `src`, `gen`, `tests`,
   `examples`, `benches`, `tools` — **tanpa** `v8/` dan `third_party/`).
2. Arahkan `[patch.crates-io]` di root `Cargo.toml` ke path lokal:

   ```toml
   [patch.crates-io]
   v8 = { path = "vendor/v8" }
   ```

3. Kini sumber crate berada di drive proyek, sehingga root dan target berbagi prefiks
   drive dan symlink tidak pernah dibuat.
4. Versi di-vendor **dipertahankan di `150.4.0`** karena URL arsip prebuilt diturunkan
   dari `CARGO_PKG_VERSION`. Jangan menaikkannya di sini; jalankan ulang
   `scripts/sync-vendor-v8.ps1` setelah menaikkan `deno_core`.

### Perubahan pada `vendor/v8/build.rs`

`build.rs` yang di-vendor tidak lagi panic saat symlink masih diperlukan
(`CARGO_TARGET_DIR` kustom di drive lain):

- **Windows, `V8_FROM_SOURCE` tidak diset, symlink gagal dibuat:**
  catat warning dan pertahankan path crate yang sebenarnya. Build prebuilt hanya membaca
  `gen/src_binding_*.rs` dari root crate, jadi symlink tidak dibutuhkan.
- **Windows, `V8_FROM_SOURCE` diset, symlink gagal dibuat:**
  tetap panic dengan pesan yang jelas. GN menghasilkan path tidak valid lintas drive, jadi
  membangun V8 dari sumber tetap menuntut direktori proyek dan target di drive yang sama.

Prekondisi lengkap dan *delta* patch dicatat di [`vendor/v8/PATCHES.md`](../vendor/v8/PATCHES.md).

---

## 3. Sinkronisasi ulang `vendor/v8`

Jalankan setelah menaikkan `deno_core` (yang men-pin versi `v8`):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/sync-vendor-v8.ps1
```

`pwsh` (PowerShell 7) **tidak** diwajibkan; skrip menarget Windows PowerShell 5.1.

Skrip akan:

1. membaca versi `v8` dari `Cargo.lock`,
2. menyalin ulang crate dari cache registry,
3. menerapkan kembali patch `build.rs`,
4. memverifikasi versi ter-pin,
5. memastikan lisensi MIT tersedia.

Skrip **gagal** bila potongan `build.rs` yang diharapkan berubah (upstream berubah) atau
versi tidak cocok. Itu memang disengaja, agar drift antara vendor dan upstream terdeteksi.

---

## 4. Prekondisi build (ringkas)

- `vendor/v8` dan direktori target cargo harus berada di **drive Windows yang sama**.
- Direktori target bawaan (`<repo>/target`) sudah memenuhi syarat itu, sehingga repo
  dapat dibangun dari `D:`, `E:`, `F:`, dan seterusnya **tanpa hak admin**.
- `V8_FROM_SOURCE=1` **tidak** didukung oleh salinan vendor yang dipangkas ini
  (tanpa `v8/` dan `third_party/`).

---

## 5. Perintah harian

```bash
cargo build --workspace
cargo test --workspace
cargo run -p wshort-app -- --doctor
```

Perintah `just` tersedia (`justfile`): `just test`, `just lint`, `just ci`, `just doctor`.

Verifikasi runtime Windows (`terminate_execution`, path jail final-path/junction) masih
tertunda — lihat [`STATUS.md`](../STATUS.md). Jangan menandai keduanya `[REAL]` sebelum
tes Windows lulus.
