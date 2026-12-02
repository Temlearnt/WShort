# ADR-0019: Vendor `v8` agar workspace dapat dibangun dari drive Windows mana pun

**Status:** Accepted

## Context

`v8` 150.4.0 (dipakai lewat `deno_core`) membuat *symlink* direktori `gn_root` di direktori
target ketika sumber crate dan direktori target berada di drive berbeda. Di Windows, membuat
*symlink* direktori butuh hak admin atau Developer Mode. Checkout di `D:`/`E:`/`F:` dengan
`CARGO_HOME` di `C:` gagal dengan `os error 1314` ("A required privilege is not held by the
client") walaupun arsip V8 prebuilt yang dipakai, bukan build dari sumber.

Upstream melacak gejala yang sama di `denoland/rusty_v8#1563` dan belum mengubah logikanya.
Karena tim bekerja di drive non-`C:` tanpa hak admin, build workspace tidak bisa diandalkan.

## Decision

- Vendor crate `v8` ke `vendor/v8` (tanpa `v8/` dan `third_party/`) dan arahkan
  `[patch.crates-io]` di root `Cargo.toml` ke path tersebut.
- Sumber crate kini berada di drive proyek, jadi root dan target berbagi prefiks drive dan
  symlink tidak pernah dibuat.
- Versi ter-vendor dipertahankan `150.4.0` karena URL arsip prebuilt diturunkan dari
  `CARGO_PKG_VERSION`. Versi tidak dinaikkan di tempat ini.
- `build.rs` ter-vendor tidak panic saat symlink masih diperlukan: build prebuilt mencatat
  warning dan memakai path sebenarnya; `V8_FROM_SOURCE` tetap gagal dengan pesan jelas karena
  GN tidak menangani path lintas drive.
- `scripts/sync-vendor-v8.ps1` menyalin ulang dari registry, menerapkan kembali patch,
  memverifikasi versi ter-pin, dan menjaga lisensi MIT. `vendor/v8/PATCHES.md` mencatat delta
  dan prekondisi drive yang sama.

## Alternatives

| Opsi | + | − |
|---|---|---|
| Minta semua developer pindah checkout ke `C:` | Tanpa kode vendor | Bergantung pada ruang disk `C:`; tidak scalable |
| Jalankan shell elevated / aktifkan Developer Mode | Tanpa kode vendor | Butuh hak admin / perubahan OS; tidak dapat diandalkan di CI dan mesin kontributor |
| Set `CARGO_TARGET_DIR` ke drive yang sama | Perubahan konfigurasi kecil | Mudah salah; `deno_core` + `v8` tetap rapuh bila target diarahkan ulang |
| Fork penuh `rusty_v8` | Kontrol penuh | Beban pemeliharaan besar untuk satu `panic!` |
| **Vendor crate + patch `build.rs` (dipilih)** | Build dari drive mana pun tanpa admin; patch terdokumentasi & dapat disinkronkan | 89k baris masuk repo; wajib re-sync saat `deno_core` naik |

## Consequences

- (+) `cargo test --workspace` lulus non-elevated di `D:`; tidak ada `gn_root` dibuat;
  `cargo tree -i v8` menunjuk ke `vendor/v8`.
- (+) Repo dapat dibangun dari `D:`, `E:`, `F:` tanpa admin atau Developer Mode.
- (−) Ukuran repo dan diff commit bertambah; `vendor/v8` adalah salinan pihak ketiga (MIT).
- (−) `V8_FROM_SOURCE=1` tidak didukung oleh salinan yang dipangkas.
- (−) Upgrade `deno_core` mewajibkan `scripts/sync-vendor-v8.ps1`; skrip gagal bila potongan
  upstream berubah, sehingga drift terdeteksi alih-alih diam-diam.
- Prekondisi: `vendor/v8` dan direktori target cargo harus berada di drive Windows yang sama.
  Detail di [`../BUILD.md`](../BUILD.md).