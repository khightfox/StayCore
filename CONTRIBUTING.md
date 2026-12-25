# Contributing to STAYCORE

Terima kasih kerana berminat menyumbang kepada **STAYCORE**.

## Prinsip Teras (Wajib Dipatuhi)

1. **100% Offline-First:** Jangan tambah dependency cloud, remote DB, akaun e-mel, atau panggilan internet wajib untuk fungsi teras.
2. **Keselamatan & Privasi:** Jangan komit fail `.db`, `.scbak`, `.scdoc`, `.log`, rahsia, kata laluan, sijil tandatangan atau data pelanggan sebenar.
3. **Wang Tepat:** Jangan gunakan floating-point (`f32`, `f64`, atau JS `number` untuk pengiraan kewangan kritikal). Gunakan integer minor units (`i64`) di Rust.
4. **RBAC di Backend:** Setiap kebenaran akses wajib disahkan dalam Rust backend, bukan hanya menyembunyikan elemen UI.
5. **Tiada Kawalan Palsu:** Jangan gabungkan butang atau halaman palsu yang tidak berfungsi ke cabang utama.
6. **Perubahan Kecil & Beruji:** Setiap modul perlu disertai unit/integration tests.

## Semakan Sebelum Pull Request

- Frontend: `npm run typecheck`, `npm run lint`, `npm run build`
- Backend Rust: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- Dokumentasi dikemas kini jika mengubah skema DB, format `.scbak`, atau aliran keselamatan.
