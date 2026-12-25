# Security Policy

## Versi yang Disokong

StayCore kini berada dalam fasa pembangunan awal **V1.0 (Pre-release)**. Keluaran stabil pertama akan disokong pada **Windows 10** dan **Windows 11**.

> **Nota Windows 10:** Sokongan umum Microsoft bagi Windows 10 telah tamat pada **14 Oktober 2025**. Jalankan StayCore pada sistem operasi yang masih menerima kemas kini keselamatan untuk perlindungan optimum.

## Melaporkan Kerentanan Keselamatan

Jika anda menemui kerentanan keselamatan (contoh: bypass RBAC, SQL injection, path traversal, kebocoran PII dalam log, atau kelemahan format `.scbak`):

- **Jangan** dedahkan isu keselamatan kritikal dalam *public issue* sebelum pembaikan tersedia.
- Gunakan mekanisme *Private Vulnerability Reporting* GitHub (apabila repositori awam dibuka) atau hubungi penyelenggara projek secara terus.
- Sertakan langkah pembiakan (*reproduction steps*), kesan risiko, dan versi StayCore yang diuji.

## Rujukan

Lihat [docs/SECURITY_THREAT_MODEL.md](docs/SECURITY_THREAT_MODEL.md) dan [docs/BACKUP_FORMAT.md](docs/BACKUP_FORMAT.md) untuk reka bentuk keselamatan & had sebenar sistem.
