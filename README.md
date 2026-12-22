<p align="center">
  <img src="assets/app-icon.png" width="76" alt="">
</p>
<h1 align="center">Floating Lyrics (Tauri v2)</h1>
<p align="center">
  Lirik lagu di atas jendela lain, tanpa perlu pindah tab.<br>
  Versi 100% native Rust + Tauri v2 — lebih ringan (~9.9 MB), tanpa Electron maupun sidecar .NET.
</p>
<p align="center">
  <a href="https://github.com/NabilAzdian/Floating-Lyrics-Tauri/archive/refs/heads/main.zip"><img alt="Unduh kode sumber ZIP" src="https://img.shields.io/badge/Unduh-Kode%20sumber%20ZIP-0f8a78?style=for-the-badge&amp;logo=github&amp;logoColor=white"></a>
  <a href="#unduh-dan-instal"><img alt="Cara instal di Windows" src="https://img.shields.io/badge/Windows-Cara%20instal-165B96?style=for-the-badge"></a>
</p>
<p align="center">
  <a href="#lagu-pertama">Cara pakai</a> · <a href="#atur-tampilan">Atur tampilan</a> · <a href="#pintasan">Pintasan</a> · <a href="#bantuan">Bantuan</a> · <a href="#pengembang">Kontak</a>
</p>
<p align="center">
  <img src="docs/preview.png" width="624" alt="Floating Lyrics menampilkan Kalibata, 2012 dari Perunggu pada menit 2:57 dengan sorotan karaoke per kata."><br>
  <sub>Pratinjau: <a href="https://music.apple.com/id/album/kalibata-2012/1867165025?i=1867165043">Kalibata, 2012</a> — Perunggu · <em>Memorandum</em></sub>
</p>

## Unduh dan instal

Untuk **Windows 10 atau 11, 64-bit (x64)** dengan **Microsoft Edge WebView2 Runtime** (sudah terpasang bawaan di Windows 10/11). Pilih sesuai berkas yang kamu punya:

| Berkas | Cara pakai |
| --- | --- |
| [Kode sumber ZIP](https://github.com/NabilAzdian/Floating-Lyrics-Tauri/archive/refs/heads/main.zip) | Ekstrak, lalu ikuti langkah di bawah. ZIP ini **bukan installer**. |
| `Floating Lyrics_0.3.0_x64-setup.exe` | Buka installer NSIS (~9.9 MB), lalu jalankan **Floating Lyrics** dari menu Start. |
| `floating-lyrics-rust.exe` | Binary standalone (~56 MB, sudah termasuk kamus IPADIC tertanam) — buka langsung tanpa instalasi. |

Cek bagian **Assets** di [GitHub Releases](https://github.com/NabilAzdian/Floating-Lyrics-Tauri/releases) untuk berkas `.exe`. Kalau belum ada, kamu bisa membuatnya sendiri dari ZIP.

### Jalankan dari ZIP

1. Pasang [Node.js 24 LTS](https://nodejs.org/en/download), [Rustup (`stable-x86_64-pc-windows-msvc`)](https://rustup.rs/), dan **Visual Studio 2022 Build Tools** (workload *Desktop development with C++*).
2. [Unduh ZIP](https://github.com/NabilAzdian/Floating-Lyrics-Tauri/archive/refs/heads/main.zip), pilih **Extract All**, lalu buka folder yang berisi `package.json`.
3. Ketik `cmd` di bilah alamat File Explorer dan tekan **Enter**. Jalankan dua perintah berikut secara berurutan:

```bat
npm ci
npm run tauri dev
```

Setelah overlay muncul, [putar lagu pertama](#lagu-pertama). Untuk menjalankan lagi dari folder yang sama, cukup pakai `npm run tauri dev`.

<details>
<summary><strong>Buat installer dan binary standalone sendiri</strong></summary>

Setelah `npm ci`, tutup aplikasi lewat ikon Floating Lyrics di dekat jam Windows, lalu pilih **Quit**. Jalankan:

```bat
npm run tauri build
```

Hasil build ada di:
- Installer NSIS: `src-tauri\target\release\bundle\nsis\Floating Lyrics_0.3.0_x64-setup.exe`
- Binary standalone: `src-tauri\target\release\floating-lyrics-rust.exe`

**Untuk pengelola:** naikkan versi di `package.json` dan `src-tauri/tauri.conf.json` sebelum build. Setelah build, unggah EXE ke GitHub Releases dengan tag yang cocok, misalnya `v0.3.0`.

</details>

<details>
<summary><strong>Pakai Git atau jalankan pengujian Rust</strong></summary>

```bat
git clone https://github.com/NabilAzdian/Floating-Lyrics-Tauri.git
cd Floating-Lyrics-Tauri
npm ci
npm run tauri dev
```

Mode pengembangan memakai Vite di port `1420`. Untuk menguji seluruh modul backend Rust (pembersih judul, matcher, NetEase YRC, Kugou KRC, Lindera IPADIC, dan terjemahan), jalankan:

```bat
cd src-tauri
cargo test
```

</details>

## Lagu pertama

1. Putar lagu di Spotify, YouTube, atau pemutar lokal yang menampilkan info lagu di kontrol media Windows.
2. Biarkan sumber di **Auto**. Kalau yang terbaca malah video dari tab lain, buka daftar sumber dan pilih **Kunci: Spotify** atau nama pemutar yang kamu pakai.
3. Floating Lyrics mencari lirik di [LRCLIB](https://lrclib.net/), NetEase, dan Kugou. Kalau versinya salah, klik **Search**, ketik judul dan artis, lalu pilih hasil **Synced** dari LRCLIB dengan durasi paling dekat.
4. Klik **Edit**, seret overlay ke posisi yang nyaman, lalu klik **Edit** lagi untuk menyimpan posisi.

**Lirik terlambat setengah detik?** Klik `+250ms` dua kali. Kalau terlalu cepat, gunakan `-250ms`. Klik angka di tengah untuk kembali ke `0ms`. Aplikasi menyimpan koreksi per lagu.

## Atur tampilan

Buka **Settings** di overlay atau dari ikon di dekat jam Windows. Perubahan langsung terlihat dan tersimpan otomatis.

<details>
<summary><strong>Tiru tampilan karaoke di gambar</strong></summary>

- **Tipografi**: pilih 3 baris, ukuran aktif 27 dan pasif 16.
- **Warna & Efek**: atur warna teks aktif ke `#76F8D5` dan warna latar ke `#061222` dengan opasitas 40%.
- **Bahasa & Karaoke**: **Otomatis** menebalkan kata yang sedang dinyanyikan. Aplikasi mengutamakan waktu asli per kata, lalu memperkirakannya jika hanya ada waktu per baris. Pilih **Hanya Waktu Asli** untuk menonaktifkan estimasi, atau **Per Baris** untuk menyorot satu baris sekaligus.

</details>

<details>
<summary><strong>Tampilkan satu baris saat bekerja</strong></summary>

Pilih **Tipografi → Jumlah Baris Lirik Tampil → 1**. Di **Layout & Kontrol**, pilih **Hover Only** agar tombol hanya muncul saat kursor mendekat. Aktifkan **Hard Lock** jika semua klik harus diteruskan ke aplikasi di belakang lirik.

</details>

<details>
<summary><strong>Baca lagu Jepang dengan romaji dan terjemahan</strong></summary>

Di **Bahasa & Karaoke**, aktifkan **Auto-Romaji Lirik Jepang**. Pilih kana, teks asli, atau romaji saja. Untuk melihat artinya, aktifkan **Terjemahan Lirik (Translate)** dan pilih bahasa tujuan. Jika bahasa lagu sudah sama dengan bahasa tujuan, terjemahan otomatis disembunyikan.

Konversi romaji berjalan lokal menggunakan kamus IPADIC tertanam (`lindera`). Pencarian lirik mengirim info lagu ke LRCLIB, NetEase, dan Kugou. Jika terjemahan aktif, teks lirik dikirim ke layanan terjemahan Google.

</details>

## Pintasan

| Tombol | Fungsi |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>E</kbd> | Aktifkan atau tutup **Edit Mode** untuk menggeser dan mengubah ukuran overlay. |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>L</kbd> | Aktifkan atau lepaskan **Hard Lock**. Saat terkunci, klik menembus overlay. |
| <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>H</kbd> | Sembunyikan atau tampilkan overlay tanpa menghentikan musik. |

## Bantuan

<details>
<summary><strong>Overlay hilang atau tidak bisa diklik</strong></summary>

Klik ikon Floating Lyrics di dekat jam Windows. Periksa **Show/Hide Overlay**, matikan **Toggle Hard Lock** jika dicentang, lalu pilih **Reset Position** jika posisi overlay di luar layar.

</details>

<details>
<summary><strong>Lirik muncul tapi tidak bergerak</strong></summary>

Hasil **Plain** hanya berisi teks. Buka **Search** dan cari versi **Synced**. Kalau tidak tersedia, lagu tersebut belum punya penanda waktu di LRCLIB.

</details>

<details>
<summary><strong>Media tidak terbaca dari browser atau Spotify</strong></summary>

Pastikan lagu sedang diputar dan muncul di kontrol media Windows (Win+G / volume flyout). Jika belum muncul, klik **Auto** di overlay atau restart pemutar musikmu.

</details>

<details>
<summary><strong>Gagal build dari kode sumber (linker `link.exe` tidak ditemukan)</strong></summary>

Pastikan **Visual Studio 2022 Build Tools** dengan komponen **Desktop development with C++** (`MSVC v143` + `Windows SDK`) sudah terpasang, lalu jalankan ulang `npm run tauri build` dari terminal baru.

</details>

Masih bermasalah? [Buka laporan di GitHub](https://github.com/NabilAzdian/Floating-Lyrics-Tauri/issues/new) dengan versi Windows, pemutar musik, dan langkah untuk mengulangi masalah.

## Pengembang

<p align="center">
  <a href="https://github.com/NabilAzdian"><img src="https://avatars.githubusercontent.com/u/77707293?s=192&amp;v=4" width="88" height="88" alt="Foto profil GitHub Nabil Azdian"></a><br>
  <strong>Nabil Azdian / Kasumi Yuu</strong>
</p>
<p align="center">
  <a href="https://github.com/NabilAzdian"><img alt="GitHub @NabilAzdian" src="https://img.shields.io/badge/GitHub-NabilAzdian-24292f?style=flat-square&amp;logo=github&amp;logoColor=white"></a>
  <a href="https://www.instagram.com/mnabzfz/"><img alt="Instagram @mnabzfz" src="https://img.shields.io/badge/Instagram-%40mnabzfz-B82C68?style=flat-square&amp;logo=instagram&amp;logoColor=white"></a>
  <a href="https://whatsapp.com/channel/0029VbEclHGBPzjUcEZhY52i"><img alt="Ikuti Channel WhatsApp" src="https://img.shields.io/badge/WhatsApp-Ikuti%20Channel-087D58?style=flat-square&amp;logo=whatsapp&amp;logoColor=white"></a>
</p>
