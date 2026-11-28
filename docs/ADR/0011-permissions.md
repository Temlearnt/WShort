# ADR-0011: Permission berbasis capability di Rust

**Status:** Accepted

## Context
Plugin harus dibatasi, tetapi embedded JS runtime bukan sandbox. SDK JS bisa dibypass.

## Decision
Gate permission di Rust pada setiap op, dengan tabel statis `method → permission`.
Manifest mendeklarasikan permission; user melihat & mencabutnya. `NativeRaw` memakai
allowlist method.

## Alternatives
1. **Gate di SDK JS** — bisa dibypass dengan `Deno.core.ops`.
2. **Tanpa permission (percaya plugin)** — tidak acceptable untuk plugin pihak ketiga.
3. **OS sandbox (AppContainer/job object)** — kuat, tapi tidak bisa memberi akses COM ke Word
   dengan mudah; ditunda ke fase 2/3.

## Consequences
- (+) Satu titik penegakan, mudah diuji.
- (−) Bukan isolasi: plugin masih bisa menghabiskan CPU/heap.
- (−) Perlu UX permission yang jelas agar user tidak "klik setuju" tanpa membaca.
