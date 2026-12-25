# STAYCORE — Model Ancaman Keselamatan (Security Threat Model)

> **Status Dokumen:** Draf Perancangan V1.0 (Fasa 0)  
> **Pendekatan:** Kejuruteraan keselamatan pragmatik — **tiada tuntutan "100% secure"** atau *security theatre*.

---

## 1. Realiti & Batasan Keselamatan Aplikasi Desktop Offline

Sebagai aplikasi desktop standalone di Windows 10/11, STAYCORE **tidak kebal** terhadap:
- Malware, keylogger, atau infostealer yang sudah berjalan di bawah akaun Windows yang sama.
- Penyerang dengan akses fizikal dan keistimewaan Administrator Windows ke atas komputer yang tidak dienkripsi (tiada BitLocker).
- Sistem operasi tanpa kemas kini keselamatan — khususnya **Windows 10 yang telah tamat sokongan umum pada 14 Oktober 2025**. (Pengguna mesti dimaklumkan secara jelas dan digalakkan menaik taraf ke OS yang disokong.)

Skop pertahanan STAYCORE ialah melindungi integriti, kerahsiaan dan ketersediaan data terhadap ancaman yang **realistik dan boleh dikawal** di peringkat aplikasi.

---

## 2. Aset Utama yang Dilindungi

| Aset | Risiko Jika Terkompromi | Kepekaan |
|---|---|---|
| Kata laluan pengguna & admin | Pengambilalihan akaun / perubahan data | Kritikal |
| Kata laluan & ciphertext backup `.scbak` | Kehilangan data atau kebocoran keseluruhan pangkalan data | Kritikal |
| Data pengenalan tetamu (nombor & salinan fail IC/pasport, opt-in) | Pencurian identiti, liabiliti privasi/undang-undang | Kritikal |
| Rekod kewangan (`invoices`, `payments`, `refunds`, `eod_closings`) | Penipuan dalaman, kehilangan jejak audit | Tinggi |
| Integriti SQLite `staycore.db` | Kerosakan data, pertindihan tempahan, hilang rekod | Tinggi |
| Fail log teks (`.log`) | Kebocoran rahsia/PII jika tidak ditapis | Sederhana–Tinggi |
| Data operasi multi-property | Akses lintas property oleh staf yang tidak berhak | Tinggi |

---

## 3. Sempadan Kepercayaan (Trust Boundaries)

1. **WebView (React/TS) ↔ Rust Backend (Tauri IPC):** Input dari frontend dianggap *tidak dipercayai* sehingga disahkan semula di backend (schema, julat, sesi, RBAC, skop `property_id`).
2. **Fail Luar ↔ Importer/Restore (`.scbak`, logo, imej bilik, dokumen tetamu):** Dianggap *berpotensi berbahaya atau rosak* (malformed headers, decompression bomb, path traversal, jenis fail palsu).
3. **Pengguna ↔ Fail Data Tempatan:** ACL folder Windows mengehadkan akses kepada pengguna semasa, tetapi sandaran luar (USB/HDD) boleh berpindah tangan — maka enkripsi `.scbak` adalah wajib.
4. **Aplikasi ↔ Fail Log Teks:** Output diagnostik dianggap lebih mudah terdedah apabila pengguna mengeksport/berkongsi log untuk troubleshooting — maka redaction mandatori.

---

## 4. Analisis Ancaman & Kawalan Mitigasi (STRIDE)

| ID | Kategori | Ancaman Konkret | Risiko | Mitigasi V1.0 | Pengesahan / Ujian |
|---|---|---|---|---|---|
| T-01 | Spoofing | Serangan teka kata laluan (brute-force) pada skrin Login | Tinggi | Hash Argon2id + salt unik; polisi ≥ 12 aksara; *failed-login tracking* + lockout sementara progresif; log ke `authentication.log` tanpa log password. | Ujian unit lockout & hash; tiada username enumeration berlebihan pada mesej ralat. |
| T-02 | Elevation | Staf (cth. Housekeeping/Receptionist) memanggil IPC command Admin/Akauntan secara terus | Kritikal | Setiap Tauri IPC command disahkan melalui `SessionGuard` + semakan `permission` & skop `property_id` **di backend Rust**. UI hanyalah kemudahan UX. | Ujian integrasi bagi setiap role cuba memanggil command terlarang → mesti ditolak. |
| T-03 | Tampering | Manipulasi jumlah invois/baki/cukai dari frontend (cth. hantar nilai `0` atau negatif) | Kritikal | Backend mengira semula semua subtotal, diskaun, cukai, FX tukaran & baki menggunakan aritmetik integer minor units (`i64`/`i128`). | Ujian unit & integrasi memintas DTO dengan nilai manipulasi. |
| T-04 | Tampering | SQL Injection melalui carian global / nama tetamu / penapis laporan | Kritikal | 100% query berparameter (*prepared statements*). Tiada penyambungan string SQL dinamik untuk nilai pengguna; nama kolum sort menggunakan *allowlist*. | Semakan kod + ujian input `' OR 1=1 --` pada semua carian. |
| T-05 | Tampering | Dua tempahan bertindih pada bilik sama akibat klik berganda / perlumbaan masa | Tinggi | Transaksi `BEGIN IMMEDIATE` + semakan overlap + SQLite `BEFORE INSERT/UPDATE` trigger sebagai pertahanan berganda. | Ujian konkurensi / transaksi bertindih. |
| T-06 | Tampering | Perubahan/padam transaksi kewangan selepas *End-of-Day Closing* | Tinggi | Tiada hard delete kewangan; `eod_closings` mengunci tarikh; pembetulan hanya melalui *adjustment* / *void* berizin yang direkod dalam `audit_events`. | Ujian cuba edit/void transaksi bertarikh yang telah ditutup. |
| T-07 | Info Disclosure | Kebocoran nombor IC/pasport, password, hash, atau kunci dalam fail `.log` | Tinggi | Redaction layer dalam `staycore-logging`; hanya log `guest_id`/`doc_id` bukan nombor dokumen; tiada `Debug` dump struct mentah yang mengandungi rahsia. | Ujian automatik regex pengimbas rahsia/PII pada output log selepas aliran penuh. |
| T-08 | Info Disclosure | Kebocoran salinan fail IC/pasport (opt-in) jika disimpan sebagai plaintext di `Attachments/` | Kritikal | Ciri dimatikan secara default; apabila diaktifkan, fail dienkripsi AES-256-GCM sebelum ditulis ke cakera (`.scdoc`), kawalan permission `guest:doc_view`, masking `****1234`, retention & pemadaman selamat. | Ujian inspeksi cakera: tiada fail `.jpg`/`.pdf` mentah dalam `Attachments/GuestDocuments/`. |
| T-09 | Tampering / DoS | Fail `.scbak` palsu, korup, diubah suai, atau *decompression bomb* semasa Restore | Tinggi | Validasi magic/header/versi & had parameter KDF; pengesahan tag GCM sebelum ekstrak; had saiz maksimum nyahmampatan streaming; DB aktif **tidak disentuh** sehingga semua pengesahan lulus. | Ujian fuzz/negatif: header rosak, bit flip ciphertext, password salah, payload melebihi had. |
| T-10 | Tampering | *Path traversal* (cth. `..\..\Windows\System32`) melalui nama fail dalam arkib backup, eksport laporan, atau lampiran | Kritikal | Canonicalize path & pastikan di dalam direktori asas yang dibenarkan; tolak symlink/drive prefix/`..`; jana nama fail storan menggunakan UUID di backend (bukan nama asal pengguna). | Ujian path traversal pada import dokumen, eksport laporan & restore. |
| T-11 | Info Disclosure | Pendedahan password backup akibat penyimpanan automatik (risiko dihalang oleh **Option B**) | Kritikal | **Option B:** Password backup **tidak pernah** disimpan pada cakera, DB, config, atau memori merentasi sesi. Guna `zeroize` pada penimbal kata laluan & kunci. Tiada fallback backup plaintext. | Semakan kod + carian memori/cakera selepas backup. |
| T-12 | Repudiation / Abuse | Penyalahgunaan prosedur *Lost Admin Password Recovery* | Tinggi | Memerlukan sama ada *one-time recovery code* (disimpan hashed Argon2id) **atau** akses fizikal bertulis ke folder data OS melalui CLI berasingan + audit log kekal. **Tidak sekali-kali** memintas enkripsi `.scbak`. | Ujian aliran recovery + pengesahan rekod audit dalam `audit_events` & `authentication.log`. |
| T-13 | Info Disclosure | Serangan XSS / skrip dalam WebView melalui nama tetamu, nota, atau templat laporan | Tinggi | CSP ketat (tiada remote script/CDN, `script-src 'self'`); React escaping lalai; sanitasi/escape semua data sebelum render HTML Print Preview; tiada `dangerouslySetInnerHTML` dengan input pengguna. | Ujian input `<script>alert(1)</script>` pada nama tetamu, nota tempahan, dan cetakan invois. |
| T-14 | Tampering | CSV Formula Injection apabila laporan dibuka dalam Excel | Sederhana | Neutralisasi sel CSV yang bermula dengan `=`, `+`, `-`, `@`, `\t`, `\r` sebelum ditulis ke fail. | Ujian eksport CSV dengan input `=CMD|' /C calc'!A0`. |
| T-15 | DoS / Integrity | Dua instance aplikasi menulis serentak atau DB diletakkan di cloud-sync/SMB | Tinggi | Single-instance lock semasa startup; pengesanan heuristik laluan OneDrive/Dropbox/UNC & paparan amaran jelas. | Ujian pelancaran dua kali & semakan amaran laluan. |
| T-16 | Availability | Kehilangan data kerana pengguna terlupa menjalankan backup (geseran UX Option B) | Tinggi | Peringatan tidak terlepas dalam Dashboard/Notifikasi bila backup terakhir > 24 jam (atau mengikut jadual); pengesahan backup selepas ditulis; peringatan sebelum tutup aplikasi jika diaktifkan. | Ujian UI notifikasi apabila backup tertunggak & tiada backup plaintext dicipta. |
| T-17 | Integrity | Kerosakan fail backup apabila kuasa terputus semasa menulis | Tinggi | Tulis ke fail `.tmp`, `sync_all()`/flush, verify struktur & bacaan balik, kemudian *atomic rename* ke `.scbak`. | Ujian kegagalan penulisan / ruang cakera penuh. |
| T-18 | Info Disclosure | Risiko tamat sokongan OS Windows 10 (14 Oktober 2025) | Tinggi | Kesan versi OS dalam `staycore-config`, papar amaran *System Health* & dokumentasikan dalam `README.md` / `SECURITY.md` supaya pengguna menaik taraf OS & mengaktifkan BitLocker. | Semakan visual pada UI System Health. |

---

## 5. Polisi Perlindungan Data Sensitif & Masking

| Data | Penyimpanan | Paparan Biasa (UI) | Log Teks (`.log`) |
|---|---|---|---|
| Password pengguna | Hash Argon2id sahaja | Tidak dipaparkan | **Dilarang** |
| Backup password | **Tidak disimpan** (Option B) | Input `type="password"` (option show/hide) | **Dilarang** |
| Nombor IC / Pasport | AES-256-GCM BLOB + HMAC lookup + `last4` | Masked (`****1234`); dedah penuh hanya dgn permission `guest:read_sensitive` + audit | **Dilarang** (guna `guest_id`) |
| Salinan fail IC/Pasport (opt-in) | Fail `.scdoc` terenkripsi (DEK per-fail) | Pratonton sementara hanya dgn permission `guest:doc_view` + audit | **Dilarang** |
| Rujukan bayaran kad | Teks rujukan manual sahaja | Papar biasa (tanpa PAN/CVV; validasi tolak corak nombor kad penuh) | ID rekod sahaja |
| Session token | Memori / SHA-256 hash | Tidak dipaparkan | **Dilarang** |

---

## 6. Pengurusan Kunci bagi Dokumen Tetamu Opt-In *(Menunggu Pengesahan O-04)*

Kerana penyimpanan salinan IC/pasport adalah **opt-in** dan dimatikan secara default:
1. Apabila diaktifkan oleh Administrator, sistem memerlukan **Document Encryption Key Strategy** yang selamat dan **boleh dipulihkan apabila berpindah komputer melalui `.scbak`**.
2. Cadangan asas:
   - Setiap fail dokumen menggunakan **DEK (Data Encryption Key) rawak 256-bit** unik dengan AES-256-GCM.
   - DEK di-wrap menggunakan **Master Document Key (MDK)** yang *tidak* disimpan sebagai plaintext dalam DB atau fail biasa.
   - Untuk kelancaran operasi harian + pemulihan lintas-komputer, MDK di-wrap menggunakan **Recovery Passphrase dokumen berasingan** (Argon2id) — **atau** digabung dengan DPAPI Windows jika pemilik menerima kebergantungan mesin (akan disahkan dalam O-04 sebelum Fasa 5).
3. Apabila dokumen dipadam mengikut polisi retention atau permintaan tetamu, fail `.scdoc` dipadam daripada cakera dan metadata ditanda `deleted_at` (serta nota audit). *(Nota jujur: pada SSD moden dengan wear-leveling, pemadaman overwrite fail tunggal tidak menjamin pemadaman fizikal 100%, sebab itu enkripsi sejak awal dengan DEK unik adalah penting — crypto-shredding).*

---

## 7. Keperluan Tauri 2 Capabilities & CSP

- **Tiada** kebenaran `shell:allow-execute`, `http`, atau akses fail bebas seluruh cakera dalam `src-tauri/capabilities/`.
- Semua operasi fail dihadkan di dalam Rust backend yang memeriksa laluan yang dibenarkan (*allowlist*).
- **Content Security Policy (CSP)** minimum dalam `tauri.conf.json`:
  - `default-src 'self'`
  - `script-src 'self'`
  - `style-src 'self' 'unsafe-inline'` *(atau ketat tanpa inline jika build membenarkan)*
  - `img-src 'self' data: blob: asset:`
  - `connect-src 'self' ipc: http://ipc.localhost`
  - **Tiada** domain internet luar dibenarkan.

---

## 8. Pendedahan Keselamatan & Polisi GitHub

- Fail `SECURITY.md` awam akan menerangkan cara melaporkan kerentanan secara bertanggungjawab.
- `.gitignore` wajib menyekat: `*.db`, `*.db-wal`, `*.db-shm`, `*.scbak`, `*.scdoc`, `*.log`, `Logs/`, `Backups/`, `Attachments/`, `Documents/`, `.env`, sijil tandatangan (`.pfx`, `.key`).
- CI GitHub Actions disyorkan menjalankan `cargo audit` (pilihan) dan semakan secret-scanning apabila repositori diterbitkan.
