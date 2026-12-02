# ADR-0019: Vendor crate `v8` untuk build Windows lintas drive

**Status:** Accepted

## Context

`v8` 150.4.0 membuat symlink `gn_root` di target directory ketika source crate
dan target directory berada di drive Windows yang berbeda. Pembuatan directory
symlink membutuhkan admin atau Developer Mode, sehingga checkout di `D:`/`E:`
dengan `CARGO_HOME` di `C:` gagal dengan error 1314 meskipun archive V8 yang
dipakai adalah prebuilt.

Upstream melacak gejala ini di denoland/rusty_v8#1563. Workaround lama adalah
meminta user mengaktifkan Developer Mode, menjalankan build sebagai admin, atau
memindahkan `CARGO_HOME`/`CARGO_TARGET_DIR`, tetapi semuanya menambah syarat
setup yang tidak terlihat.

## Decision

- Salin source crate `v8` yang dipin `Cargo.lock` ke `vendor/v8` dan arahkan
  `[patch.crates-io]` ke path tersebut.
- Pertahankan versi manifest sama dengan versi di `Cargo.lock`, karena URL
  archive prebuilt dihitung dari `CARGO_PKG_VERSION`.
- Patch `build.rs`:
  - build prebuilt: jika symlink gagal, tulis warning dan gunakan real path;
  - `V8_FROM_SOURCE=1`: tetap gagal dengan pesan yang menjelaskan syarat
    same-drive.
- Sinkronisasi vendor dilakukan oleh `cargo xtask sync-vendor-v8`, bukan skrip
  PowerShell, supaya Windows, macOS, dan Linux memakai implementasi yang sama.
- Archive prebuilt V8 tidak disimpan di repo. Build script tetap mengunduhnya
  dari GitHub ke target directory.

## Consequences

- Build Windows lintas drive tidak membutuhkan admin atau Developer Mode.
- Repo menyimpan source crate `v8` yang harus disinkronkan setiap kali
  `deno_core` mengganti versi `v8`.
- `cargo xtask sync-vendor-v8 --check` menjadi drift gate di CI.
- `V8_FROM_SOURCE=1` tidak didukung oleh vendor copy yang dipangkas ini; build
  dari source tetap membutuhkan checkout dan target di drive yang sama.
- Archive prebuilt tetap membutuhkan network atau `RUSTY_V8_ARCHIVE` untuk build
  offline.

## Alternatives considered

- **Minta Developer Mode/admin:** tidak portabel dan gagal diam-diam di CI.
- **`CARGO_HOME`/`CARGO_TARGET_DIR` same-drive:** berhasil, tetapi mengubah
  setup global user dan tidak terlihat dari repo.
- **Vendor archive prebuilt:** ukurannya ratusan MB per platform dan tidak
  cocok untuk Git biasa.
- **Fork penuh `rusty_v8`:** menambah beban maintenance lebih besar daripada
  patch satu blok di `build.rs`.
