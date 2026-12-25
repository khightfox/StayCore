# STAYCORE — Panduan Pengguna (V1.0)

## 1. Pelancaran Pertama (Initial Setup)
1. Buka aplikasi desktop `staycore-desktop.exe` (tiada sambungan internet diperlukan).
2. Cipta akaun **Administrator** pertama menggunakan **Username** (≥ 4 aksara) dan **Password** (≥ 8 aksara). **Tiada e-mel diperlukan.**
3. **Simpan/cetak 6 kod pemulihan sekali guna (Recovery Codes)** yang dipaparkan hanya sekali. Kod ini boleh menetapkan semula password login admin, tetapi **tidak boleh** membuka fail backup `.scbak`.

## 2. Aliran Kerja Harian
1. **Properties & Rooms:** Cipta satu atau beberapa property (cth. `MYR` atau `SGD`), peraturan cukai (cth. `SST 8%`), jenis bilik, dan bilik.
2. **Guests:** Daftarkan profil tetamu. Nombor IC/pasport (pilihan) disimpan terenkripsi dan dipaparkan sebagai `****1234`.
3. **Calendar & Bookings:** Tempah bilik mengikut tarikh (`check_in` inklusif, `check_out` eksklusif). Sistem menyekat pertindihan bilik secara automatik dan membekukan harga malam (*rate snapshot*). Gunakan **Room Timeline (14-Day Grid)** untuk memantau tempahan.
4. **Front Desk:** Klik **Check-in** apabila tetamu tiba (status bilik → `Occupied`) dan **Check-out** semasa pulang (status bilik → `Cleaning` dan tugasan Housekeeping dicipta automatik).
5. **Billing & Payments:** Klik **Issue Invoice** untuk menjana invois lengkap cukai property. Rekod bayaran manual termasuk **mata wang asing** (tetapkan mata wang asal & kadar FX).
6. **Housekeeping & EOD:** Lengkapkan pembersihan (`Start Cleaning → Send to Inspection → Mark Ready`), rekod penyelenggaraan/perbelanjaan, dan jalankan **End-of-Day Closing (EOD)** untuk mengunci tarikh perniagaan.
7. **Print & Reports:** Pratonton Laporan Harian dalam saiz A4, A5, Letter, Thermal 80mm/58mm, atau eksport ke **CSV** / **Excel (.xlsx)**.
8. **Backup (.scbak):** Jalankan backup terenkripsi setiap hari dengan memasukkan *backup password* (**Option B**).
9. **Staff & Logs:** Cipta akaun staf mengikut role, jalankan *Health Check*, dan semak fail log teks dalam **Log Explorer**.

## 3. Troubleshooting Ringkas
- **Ralat `ROOM_BOOKING_OVERLAP`:** Bilik sudah mempunyai tempahan aktif bagi julat tarikh yang bertindih. Pilih bilik lain atau tukar tarikh.
- **Ralat `Business date ... is closed`:** Tarikh tersebut sudah dikunci oleh EOD Closing. Rekod pelarasan pada tarikh terbuka seterusnya.
- **Akaun terkunci sementara:** Selepas 5 percubaan login gagal berturut-turut, akaun dikunci selama 15 minit.
