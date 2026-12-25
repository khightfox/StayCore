# STAYCORE — Nota Keselamatan Operasi

- **Offline-First:** Semua data kekal di `%LOCALAPPDATA%\STAYCORE\`; tiada panggilan internet, akaun e-mel, atau pangkalan data awan.
- **Autentikasi & RBAC:** Password di-hash menggunakan **Argon2id**. Kebenaran (`permission`) dan skop `property_id` disahkan **di backend Rust** untuk setiap perintah Tauri IPC.
- **Perlindungan Data Kewangan:** Semua amaun menggunakan **integer minor units** (`i64`/`i128` pertengahan, **sifar floating-point**). Rekod bayaran kad menolak corak nombor kad penuh (Luhn PAN guard). Tarikh yang telah ditutup oleh *End-of-Day Closing* dikunci daripada pengubahsuaian senyap.
- **Privasi Tetamu:** Nombor IC/pasport dienkripsi AES-256-GCM, diindeks menggunakan HMAC-SHA256, hanya dipaparkan secara *masked* (`****1234`), dan **tidak pernah ditulis ke fail log teks**.
- **Log Teks:** Disimpan di `Logs\Current\` (dan di-rotate ke `Logs\Archive\`) dengan penapisan automatik (*redaction*) ke atas `password`, `hash`, `token`, `secret`, `key`, `ic_number`, `passport`, `card_number`, dan `cvv`.
- **Risiko Windows 10:** Sokongan umum Windows 10 tamat pada **14 Oktober 2025**. Gunakan OS yang masih menerima kemas kini keselamatan dan aktifkan BitLocker.

Lihat analisis STRIDE penuh dalam [SECURITY_THREAT_MODEL.md](SECURITY_THREAT_MODEL.md).
