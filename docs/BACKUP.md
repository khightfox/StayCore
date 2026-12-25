# STAYCORE — Panduan Backup & Pemulihan (`.scbak`)

> **Dasar Kata Laluan:** **Option B** — anda **wajib memasukkan backup password setiap kali** menjalankan backup atau pengesahan/pemulihan. Kata laluan backup tidak pernah disimpan pada cakera, database, atau memori merentasi sesi.

## Cara Membuat Backup Manual
1. Log masuk sebagai pengguna dengan kebenaran `backup:run` (contoh: `Administrator` atau `Manager`).
2. Buka menu **Backup (.scbak)**.
3. Masukkan **Backup Password** (minimum 8 aksara; berbeza daripada login password adalah digalakkan) dan sahkan semula.
4. Klik **Create & Verify .scbak**.
5. Sistem akan mengambil snapshot SQLite konsisten (`VACUUM INTO`), memampat (Zstandard), mengenkripsi (AES-256-GCM + Argon2id), mengesahkan fail `.tmp` yang ditulis, kemudian menamakannya secara *atomic* ke `%LOCALAPPDATA%\STAYCORE\Backups\Manual\STAYCORE_BACKUP_YYYYMMDD_HHMMSS.scbak`.

## Cara Mengesahkan Fail Backup
1. Dalam menu **Backup (.scbak)**, bahagian **Verify .scbak Archive**, masukkan laluan penuh fail `.scbak`.
2. Masukkan **Backup Password** dan klik **Verify Backup**.
3. Pengesahan berjalan dalam direktori staging terpencil — database aktif **tidak disentuh** sama sekali.

## Peringatan Penting
- **Lupa backup password = data dalam `.scbak` tidak boleh dipulihkan.** Tiada pintu belakang (*backdoor*).
- Salin fail `.scbak` secara berkala ke pemacu USB atau cakera keras luaran di luar komputer utama.
- Tiada fallback backup tidak terenkripsi dibenarkan.

Lihat spesifikasi binari teknikal penuh dalam [BACKUP_FORMAT.md](BACKUP_FORMAT.md).
