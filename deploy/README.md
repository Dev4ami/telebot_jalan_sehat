# Deploy jalan_sehat ke home server

Target: **2 service** di home server — Postgres, dan `jalan-sehat` (satu proses gabungan:
web dashboard + Telegram bot). Akses lapangan lewat **Cloudflare Tunnel** (HTTPS, tanpa
buka port router). Bot nyala otomatis kalau `TELOXIDE_TOKEN` diisi; kosong = web saja.

```
                         Cloudflare edge (HTTPS)
HP lapangan ──internet──►  undian.contoh.com  ──tunnel──►  cloudflared
                                                              │ 127.0.0.1:8080
  HOME SERVER ┌──────────────────────────────────────────────┼─────────────┐
              │  [1] postgres  127.0.0.1:5432 (lokal, tak diekspos)         │
              │  [2] jalan-sehat (SATU proses):                             │
              │        • web  127.0.0.1:8080 ◄── cloudflared ── serve PWA   │
              │        • bot  (tanpa port; polling ke Telegram cloud)       │
              └────────────────────────────────────────────────────────────┘
```

Contoh path repo di server: `/opt/jalan_sehat`. Contoh user Linux: `jalan`.
Ganti sesuai punyamu.

---

## 0. Prasyarat di home server
- Linux + systemd
- Postgres sudah jalan (`postgresql.service`)
- Rust toolchain (`rustup`) untuk build release
- `cloudflared` terpasang & sudah login (`cloudflared tunnel login`)

---

## 1. Ambil kode + siapkan .env
```bash
sudo mkdir -p /opt/jalan_sehat
sudo chown jalan:jalan /opt/jalan_sehat
# salin repo ke /opt/jalan_sehat (git clone / rsync / scp)

cd /opt/jalan_sehat
cp .env.example .env
$EDITOR .env      # isi DATABASE_URL, TELOXIDE_TOKEN, ALLOWED_USER_IDS
chmod 600 .env    # .env berisi rahasia — batasi akses
```

## 2. Siapkan database Postgres
```bash
sudo -u postgres psql -c "CREATE USER jalan WITH PASSWORD 'ganti-password';"
sudo -u postgres psql -c "CREATE DATABASE jalan_sehat OWNER jalan;"
# Skema dibuat otomatis saat server pertama kali start (migrate()).
```
Pastikan `DATABASE_URL` di `.env` cocok. Biarkan host `127.0.0.1` — **jangan** ekspos DB.

## 3. Build release
```bash
cd /opt/jalan_sehat
cargo build --release -p jalan-sehat-app
```
Menghasilkan `target/release/jalan-sehat` (satu binary: web + bot).

> PWA offline butuh artefak WASM. Build sekali (butuh `wasm-pack`):
> ```bash
> cd crates/wasm && wasm-pack build --target web --out-dir ../server/static/pkg
> ```

## 4. Pasang service systemd
```bash
sudo cp deploy/jalan-sehat.service /etc/systemd/system/
# Cek User= dan WorkingDirectory= cocok dengan setup-mu.

sudo systemctl daemon-reload
sudo systemctl enable --now jalan-sehat

# Cek:
systemctl status jalan-sehat
journalctl -u jalan-sehat -f            # lihat log live (web + bot satu stream)
```
Uji lokal di server: `curl -s http://127.0.0.1:8080/api/health`

## 5. Cloudflare Tunnel (expose server saja)
```bash
cloudflared tunnel create jalan-sehat        # catat UUID + path .json kredensial
sudo cp deploy/cloudflared-config.yml /etc/cloudflared/config.yml
sudo $EDITOR /etc/cloudflared/config.yml     # isi UUID, credentials-file, hostname

cloudflared tunnel route dns jalan-sehat undian.contoh.com   # bikin DNS
sudo cloudflared service install             # jalan sebagai service
systemctl status cloudflared
```
Buka `https://undian.contoh.com` dari HP → dashboard muncul, HTTPS aktif → PWA
bisa di-install & jalan offline.

---

## Setelah update kode
```bash
cd /opt/jalan_sehat && git pull
cargo build --release -p jalan-sehat-app
sudo systemctl restart jalan-sehat
```

## Keamanan — ringkas
- **DB tak pernah diekspos.** Hanya `127.0.0.1:5432`; tak ada ingress Tunnel ke DB.
- **Server bind `127.0.0.1:8080`.** Cuma cloudflared (lokal) yang menjangkau.
- **Bot tanpa port masuk** — outbound ke Telegram.
- **`.env` mode 600**, tak di-commit (ada di `.gitignore`).
- ⚠️ **Dashboard belum ada autentikasi** — dengan Tunnel, URL-nya publik. Siapa tahu
  URL bisa baca/ubah data. Sebelum dipakai serius, pasang **Cloudflare Access**
  (Zero Trust → Access, batasi ke email-mu; nol perubahan kode) atau minta auth
  di level aplikasi ditambahkan.
```
