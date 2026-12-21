# amrigolek Video Tutorial Maker

Aplikasi desktop Windows untuk membuat video tutorial: rekam layar, naskah per langkah, suara AI, dan ekspor MP4.

Status: **Tahap 1, bagian 1–2** (kerangka, layar Pengaturan, perekam layar + mikrofon). Naskah, ekspor, dan Mode Otomatis menyusul.

## Stack

- Tauri 2 (mesin Rust) + React 19 + TypeScript + Vite
- Tailwind CSS 4, komponen bergaya shadcn/ui
- i18next: Bahasa Indonesia (default) dan Inggris

## Menjalankan di Windows

Prasyarat: Node.js LTS, Rust (toolchain msvc), Visual Studio Build Tools (C++), WebView2.

```
npm install
npm run ffmpeg:unduh
npm run tauri dev
```

`npm run ffmpeg:unduh` mengunduh FFmpeg (dipakai perekam dan ekspor) ke `src-tauri/binaries/`. Berkas itu tidak masuk repo. Versi dan SHA-256 dikunci di `scripts/ffmpeg.lock.json`. Cukup dijalankan sekali, dan lagi bila versinya diganti.

Installer: `npm run tauri build`, hasilnya di `src-tauri/target/release/bundle/`.

## Perintah cek

| Perintah | Guna |
|---|---|
| `npm run typecheck` | Cek tipe TypeScript |
| `npm run lint` | ESLint |
| `npm test` | Tes unit frontend |
| `cargo test` (di `src-tauri/`) | Tes unit Rust |
| `npm run dev` | Tampilan saja di browser, dengan mesin tiruan di memori |

## Struktur

```
src/                     tampilan React
  app/                   kerangka: sidebar dan daftar layar (screens.ts)
  screens/               layar Proyek dan Pengaturan
  features/settings/     form Pengaturan dan jembatan ke Rust (backend.ts)
  components/ui/         komponen dasar
  i18n/                  id.json, en.json
src-tauri/src/           mesin Rust
  commands.rs            perintah yang dipanggil tampilan
  settings.rs            pengaturan non-rahasia (settings.json)
  secrets.rs             kunci API (.env di folder data aplikasi)
  providers/             VoiceProvider (ElevenLabs, Azure) dan cek Claude/OpenAI
```

## Kunci API dan pengaturan

Repo ini **public**. Kunci API tidak pernah disimpan di repo.

- Semua isian penyedia diisi manual di layar Pengaturan. Tidak ada Voice ID, Model ID, atau region bawaan di kode.
- Kunci API disimpan di `%APPDATA%\id.amrigolek.videotutorialmaker\.env` (teks biasa, di luar repo). Nama variabelnya ada di `.env.example`.
- Isian lain disimpan di `settings.json` di folder yang sama.
- Panggilan ke ElevenLabs, Azure, Claude API, dan OpenAI API hanya dilakukan dari sisi Rust. Nilai kunci tidak pernah dikirim ke tampilan.

Kode lain membaca pengaturan lewat `settings::load(dir)` dan kunci lewat `secrets::get(dir, SecretId)`.

## Aturan kode

- Teks UI selalu lewat kunci i18n di `id.json` dan `en.json`, tidak ditulis langsung di komponen.
- Layar baru didaftarkan di `src/app/screens.ts`.
