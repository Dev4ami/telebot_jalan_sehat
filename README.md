# jalan_sehat — manajer undian jalan sehat

Alat pelacak kartu undian untuk **peserta** jalan sehat. Kamu pegang banyak kartu
(100++), panitia menarik nomor acak — saat sebuah nomor diumumkan, program ini
menjawab **instan**: *punya kita? dipegang siapa (orang 1 / orang 2)? sudah menang?*

Bukan alat panitia. Fokusnya **lookup cepat** di lapangan + rekap.

```
        ┌─────────────────────────────────────────────────────────────┐
        │                     HOME SERVER (rumah)                      │
        │                                                              │
        │   Postgres ◄──── jalan-sehat (1 proses) ────► Telegram cloud │
        │   127.0.0.1:5432     │  web :8099  │  bot          │         │
        └──────────────────────┼─────────────┼───────────────┼─────────┘
                                │             │               │
                    Cloudflare Tunnel /       │          chat kamu
                    localhost (HTTPS)         │               │
                                │             │               ▼
              ┌─────────────────▼──┐   serve PWA           📱 HP
              │  Dashboard web     │   (wasm) ──────►  Cek Undian Offline
              │  (input, rekap)    │                   (jalan tanpa sinyal)
              └────────────────────┘
```

## Kenapa begini

- **Lapangan sering tanpa sinyal.** Maka lookup harus jalan **offline** di HP.
- **Offline & online harus jawab identik.** Maka logika inti ditulis sekali di Rust
  (`core`) dan dipakai server (native) **dan** browser (WASM) — tak ada implementasi
  JS kedua yang bisa beda.
- **Data pribadi, tak diumbar.** Postgres cuma di localhost, tak pernah diekspos.

## Dua cara pakai di lapangan

| Kondisi | Alat | Cara |
|---|---|---|
| Ada sinyal | **Bot Telegram** | ketik nomor → balas MENANG/tidak |
| Tanpa sinyal | **PWA offline** | sudah sync sebelumnya → lookup dari data di HP |

Alur sync dua arah:
- **▼ sebelum berangkat** (ada sinyal): download snapshot event ke HP.
- **▲ setelah pulang** (ada sinyal): push menang yang dicatat offline ke server.

---

## Arsitektur (workspace crates)

```
crates/
├── core          Otak: logika domain murni, TANPA I/O. Normalisasi nomor,
│                 lookup, parse batch, snapshot, recap, tipe error. Satu-satunya
│                 sumber kebenaran logika — dipakai semua crate lain.
├── repo-memory   Backend TicketRepo in-memory (dev & test).
├── repo-postgres Backend TicketRepo Postgres (produksi, sqlx).
├── server        Lapisan web (axum): REST API + serve dashboard & PWA. Juga LIB.
├── bot           Bot Telegram (teloxide): lookup + kelola menang. Juga LIB.
├── wasm          Bungkus core ke WASM → PWA jalankan logika Rust yang sama.
└── app           Binary GABUNGAN `jalan-sehat`: web + bot dalam 1 proses.
```

**Seam kunci:** trait `TicketRepo` (async) di `core`. Semua penyimpanan lewat sini,
jadi backend bisa ditukar (memory ↔ Postgres) tanpa sentuh logika atau handler.

### Kenapa nomor dinormalisasi

Nomor kartu ditulis beragam: `0473`, `473`, `04 73`. Semua itu **kartu yang sama**.
`core` menyimpan dua bentuk: `number_raw` (tampilan, apa adanya) dan `number_norm`
(untuk cocok — buang nol depan, huruf besar, buang spasi). Lookup pakai `norm`,
tampilan pakai `raw`. Jadi ketik `473` cocok dengan kartu `0473`.

---

## Binary yang tersedia

| Binary | Isi | Kapan |
|---|---|---|
| **`jalan-sehat`** (`crates/app`) | web + bot, 1 proses | **produksi / dipakai** |
| `jalan-sehat-server` | web saja | dev/debug web |
| `jalan-sehat-bot` | bot saja | dev/debug bot |

Binary gabungan memilih **satu** backend dan membagikannya ke web + bot → data
selalu konsisten. Bot **opsional**: nyala hanya kalau `TELOXIDE_TOKEN` diisi;
kosong = web saja (tanpa error).

---

## Konfigurasi (env / `.env`)

`.env` di root dibaca otomatis saat start (real env menang atas `.env`).
Salin dari contoh:

```bash
cp .env.example .env
```

| Var | Dipakai | Default |
|---|---|---|
| `DATABASE_URL` | server, bot | kosong → in-memory (dev, tak persist) |
| `BIND` | server | `127.0.0.1:8099` (di container **harus** `0.0.0.0:8099`) |
| `TELOXIDE_TOKEN` | bot | wajib untuk bot; kosong → bot mati |
| `ALLOWED_USER_IDS` | bot | kosong → **tolak semua** (fail-closed) |
| `RUST_LOG` | semua | `info` |
| `JALAN_TEST_DATABASE_URL` | test pg | kosong → test pg di-skip |

> Password di `DATABASE_URL` harus URL-encoded (mis. `@` → `%40`).
> LAN plaintext boleh tambah `?sslmode=disable`.

---

## Jalankan lokal (dev)

**Butuh:** Rust (edition 2024), dan untuk PWA: `wasm-pack`. Postgres opsional.

```bash
# 1. build WASM sekali (untuk PWA offline)
cd crates/wasm && wasm-pack build --target web --out-dir ../server/static/pkg && cd ../..

# 2. (opsional) buat DB Postgres — tanpa ini pakai in-memory
#    isi DATABASE_URL di .env, lalu:
#    sqlx database create      # butuh sqlx-cli; skema dibuat otomatis saat start

# 3. jalankan gabungan (web + bot)
cargo run -p jalan-sehat-app
```

Buka **http://127.0.0.1:8099** — dashboard admin. PWA lapangan di **/field.html**.

Bot: isi `TELOXIDE_TOKEN` + `ALLOWED_USER_IDS` di `.env` dulu. Cari user id kamu
lewat @userinfobot, atau bot balas id-mu saat akses ditolak pertama kali.

> **Catatan PWA:** service worker butuh `localhost`/`127.0.0.1` atau HTTPS. Buka
> dari HP lain via `192.168.x.x` **tanpa** HTTPS → service worker diblokir browser.
> Untuk itu pakai Cloudflare Tunnel (lihat `deploy/`).

---

## Cara pakai (alur lengkap)

1. **Buat event** di dashboard (nama + tanggal, tandai aktif).
2. **Tambah pemegang** (mis. "Saya", "Teman").
3. **Input kartu**: tempel nomor / rentang — `001-060, 0473, 100-105`. Rentang
   otomatis di-expand, nol depan dipertahankan.
4. **Sebelum jalan (▼)**: buka `/field.html` di HP saat masih ada sinyal → **Sync**.
5. **Di lapangan**: nomor diumumkan → ketik di bot (ada sinyal) atau PWA (offline).
   Kalau MENANG & belum tercatat → catat hadiahnya (PWA antre offline).
6. **Setelah pulang (▲)**: di PWA, tekan **Kirim** → menang lapangan push ke server.
7. **Rekap**: `/recap` di bot atau dashboard → total kartu, menang, per pemegang.

---

## Perintah bot

| Kirim | Aksi |
|---|---|
| `0473` (nomor polos) | **hot path** → MENANG (pemegang) / bukan punya kita |
| `/cek 0473` | sama, eksplisit |
| `/menang 0473 Sepeda` | catat menang |
| `/events` | daftar event → tap buat pilih (per-chat) |
| `/klaim` | daftar menang → tap toggle diambil, ada tombol hapus |
| `/recap` | rekap event aktif |
| `/help` | bantuan |

Akses **fail-closed**: hanya user id di `ALLOWED_USER_IDS` yang dilayani.

---

## API HTTP (ringkas)

Semua di bawah `/api`. Body & respons JSON.

| Metode & path | Fungsi |
|---|---|
| `GET/POST /api/events` | daftar / buat event |
| `GET /api/events/{id}/recap` | rekap |
| `GET/POST /api/events/{id}/tickets` | daftar / tambah kartu (`{holder_id, numbers}`) |
| `POST /api/events/{id}/lookup` | cek nomor (`{number}`) |
| `GET/POST /api/events/{id}/wins` | daftar / catat menang (`{number, prize}`) |
| `GET /api/events/{id}/export` | snapshot event (leg ▼) |
| `POST /api/import` | import snapshot berisi menang (leg ▲, idempoten) |
| `GET/POST /api/holders` | daftar / buat pemegang |
| `PUT /api/wins/{id}/claimed` | tandai hadiah sudah diambil (`{claimed}`) |
| `GET /api/health` | health check |

Kode status: `404` tidak ada, `409` duplikat (kartu/menang), `400` input salah,
`500` galat backend.

---

## Deploy ke home server

Lihat **[`deploy/README.md`](deploy/README.md)** — langkah lengkap: build release,
1 unit systemd (`jalan-sehat.service`), Cloudflare Tunnel (expose **web saja**,
DB & bot tetap tak terjangkau internet).

**Keamanan inti:**
- Postgres hanya `127.0.0.1` — tak pernah diekspos.
- Web bind `127.0.0.1`, akses luar lewat Tunnel/VPN (HTTPS).
- Bot tanpa port masuk (polling keluar ke Telegram).
- `.env` mode `600`, tak di-commit.
- ⚠️ Dashboard **belum ada autentikasi**. Lewat Tunnel = publik → siapa tahu URL
  bisa baca/ubah data. Sebelum dipakai serius, pasang **Cloudflare Access**
  (batasi ke email-mu, nol perubahan kode) atau tambah auth aplikasi.

---

## Test

```bash
cargo test --workspace --exclude jalan-sehat-wasm
```

Test Postgres (`crates/repo-postgres/tests/pg_flow.rs`) jalan hanya bila
`JALAN_TEST_DATABASE_URL` di-set; kalau tidak, di-skip.

Cross-check WASM↔server (logika offline == online) di `crates/wasm/test_node.mjs`.

---

## Catatan platform

`.cargo/config.toml` memperbesar stack main-thread jadi 8 MiB **khusus Windows
(MSVC)** — default 1 MiB terlalu kecil untuk future handler teloxide di build
debug (di Linux default 8 MiB sudah cukup). Build Linux tak terpengaruh.

## Lisensi

MIT.
