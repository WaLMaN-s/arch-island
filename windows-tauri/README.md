# Arch Island untuk Windows 10/11 (Branch `feat/windows`)

Versi **Windows MVP** dari **Arch Island / Arch-dinamic** dibangun menggunakan **Tauri v2 + WebView2** (sudah bawaan Windows 10/11) dengan backend Rust + Win32 API.

> Branch `feat/native-gtk` (Arch Linux + i3wm) tetap terpisah dan tidak tersentuh.
>
> **Panduan khusus install, izin SmartScreen, menyembunyikan taskbar Windows & autostart default:** lihat **[INSTALL_WINDOWS.md](INSTALL_WINDOWS.md)**.

---

## Fitur yang Sudah Jalan di Windows MVP

| Fitur | Implementasi Windows |
|---|---|
| **NotchNook Top-Flush & Dual Tema** | Always-on-top di `y = 0`, transparan, concave ears, dual tema **Arch Glass** & **Mac Dynamic Island (`#000000`)** |
| **Controls (CPU / RAM / Battery / Wi-Fi)** | `sysinfo` + Win32 `GetSystemPowerStatus` + `netsh wlan show interfaces` + shortcut cepat ke Windows Settings (`ms-settings:`) |
| **Caffeine (Keep Awake)** | Win32 `SetThreadExecutionState(ES_CONTINUOUS \| ES_SYSTEM_REQUIRED \| ES_DISPLAY_REQUIRED)` |
| **Volume & Media Control** | Win32 `keybd_event` (Play/Pause, Next, Prev, Mute, Vol +/-) |
| **Now Playing & Lirik Blur ala `ytm-rs`** | WinRT SMTC (`GlobalSystemMediaTransportControls`) + LRCLIB (duration-matched + `[offset]`) + **mode setengah layar (`⛶`)** + offset **`− / + 0.5s`** |
| **Power Menu (2-klik aman)** | `LockWorkStation`, `SetSuspendState` (otomatis lepas Caffeine dulu), `shutdown /r`, `shutdown /s` |
| **Tasks, Jadwal Kuliah & Clipboard History** | Simpan offline otomatis di `%APPDATA%\arch-island\windows_state.json` + PowerShell Clipboard bridge |

---

## Tutorial 1 — Download `.exe` / Installer dari GitHub Actions (Paling Mudah)

Kamu **tidak perlu install Rust** di Windows jika hanya ingin mencoba hasilnya:

1. Buka repo GitHub → tab **Actions** → workflow **Windows Build (Tauri v2)**.
2. Klik run terbaru yang bertanda hijau ✅ (branch `feat/windows`).
3. Scroll ke bagian **Artifacts** → download **`arch-island-windows`**.
4. Ekstrak file `.zip`, lalu pilih salah satu:
   - **Portable:** langsung jalankan `arch-island-windows.exe`
   - **Installer:** jalankan `Arch Island_0.2.0_x64-setup.exe` (NSIS) atau `.msi`
5. Jika muncul layar biru **Windows Defender SmartScreen** (*"Windows protected your PC"*), klik **More info** → **Run anyway** (normal untuk aplikasi open-source yang belum ditandatangani sertifikat berbayar).

---

## Tutorial 2 — Build Sendiri di Windows 10/11

### A. Install Prasyarat
1. **Microsoft Edge WebView2 Runtime** (di Windows 11 biasanya sudah ada).
   - Cek / install dari: https://developer.microsoft.com/en-us/microsoft-edge/webview2/
2. **Visual Studio Build Tools** (C++ Desktop Development):
   - Download dari: https://visualstudio.microsoft.com/visual-cpp-build-tools/
   - Centang **Desktop development with C++** lalu Install.
3. **Rust (`rustup`)**:
   - Download & jalankan `rustup-init.exe` dari https://rustup.rs/
   - Pilih default installation (`1`).

### B. Clone Branch `feat/windows` & Compile
Buka **PowerShell** atau **Windows Terminal**:

```powershell
git clone -b feat/windows https://github.com/WaLMaN-s/arch-island.git
cd arch-island\windows-tauri

# Install Tauri CLI v2 (cukup sekali)
cargo install tauri-cli --version "^2"

# Jalankan mode development
cargo tauri dev

# Atau build file .exe & installer release
cargo tauri build
```

Hasil build ada di:
- Portable `.exe`: `windows-tauri\src-tauri\target\release\arch-island-windows.exe`
- Installer NSIS: `windows-tauri\src-tauri\target\release\bundle\nsis\*.exe`
- Installer MSI: `windows-tauri\src-tauri\target\release\bundle\msi\*.msi`

---

## Tutorial 3 — Cara Penggunaan Sehari-hari

### 1. Membuka & Menutup Notch
- Saat tertutup (**Compact Notch**), Arch Island muncul tipis di tengah atas layar (`y = 0`) menampilkan logo Arch, tanggal, jam live, baterai, dan badge **`☕`** (Caffeine) / **`🔕`** (DND).
- **Klik notch** untuk membuka menu utama. Klik tombol **`✕`** atau tekan **`Esc`** untuk menutup kembali.

### 2. Menggunakan Setiap Tab
- **⚙ Controls:**
  - Lihat **CPU %**, **RAM %**, dan **Baterai %** secara langsung.
  - Klik **Wi-Fi**, **Bluetooth**, **Display**, atau **Audio Output** untuk info cepat & membuka Windows Settings terkait (`ms-settings:`).
  - Klik **`☕ Caffeine`** untuk mencegah layar mati/sleep saat menonton film (otomatis dilepas saat klik Sleep).
  - Klik **`●` (tombol bulat di samping DND)** untuk beralih antara tema **Arch Glass** dan **Mac Dynamic Island (hitam)**.
  - Gunakan tombol **`🔉 -`**, **`🔇 Mute`**, **`🔊 +`** untuk kontrol volume cepat.
- **♫ Music + Lirik Blur (`ytm-rs`):**
  - Otomatis membaca lagu yang sedang diputar di Spotify, Chrome/Edge (YouTube Music), Firefox, atau VLC via Windows SMTC.
  - **Klik cover album** untuk membuka lirik sinkron berlatar blur.
  - Klik **`⛶`** di pojok kanan atas lirik untuk **mode setengah layar** (menyembunyikan bar menu atas, tombol **`← Kembali`** tetap ada). Klik **`← Kembali`** atau tekan **`Esc`** untuk kembali ke ukuran normal.
  - Jika lirik terasa terlalu cepat/lambat, klik **`−`** (mundurkan `0.5s`) atau **`+`** (majukan `0.5s`); klik angka offset untuk reset ke **`0.0s`**.
- **☑ Tasks:** Ketik tugas → tekan **Enter** atau **`+ Tambah`**. Klik tugas untuk menandai selesai, klik **`✕`** untuk hapus.
- **🎓 Kuliah:** Pilih hari (**Senin–Sabtu**), masukkan nama mata kuliah & jam, lalu klik **`+`**.
- **📋 Clip:** Klik item riwayat clipboard mana pun untuk langsung disalin ulang (`Ctrl+V`).
- **⏻ Power Menu:** Memakai konfirmasi **2-klik aman** (klik pertama berubah menjadi `Yakin ...?`, klik kedua mengeksekusi): `Lock Screen`, `Sleep`, `Restart`, dan `Power Off`.

### 3. Shortcut Keyboard
- **`←` / `→`** : Pindah tab (`Controls ↔ Music ↔ Tasks ↔ Kuliah ↔ Clip`)
- **`P`** : Buka Power Menu
- **`Esc`** : Keluar lirik setengah layar / tutup notch

### 4. Keamanan & Taskbar Windows
- **Aman:** Tidak mengubah file sistem Windows, tidak mematikan `explorer.exe`, dan data hanya disimpan di `%APPDATA%\arch-island\windows_state.json`.
- **Taskbar tetap utuh:** Berjalan dengan `skipTaskbar: true` di tepi atas (`y = 0`).
- **Tips Auto-Hide Taskbar (opsional):**
  - **Windows 11:** Klik kanan taskbar → **Taskbar settings** → **Taskbar behaviors** → centang **Automatically hide the taskbar**.
  - **Windows 10:** Klik kanan taskbar → **Taskbar settings** → aktifkan **Automatically hide the taskbar in desktop mode**.

---

## Tutorial 4 — Autostart Saat Windows Menyalakan Laptop

1. Tekan **`Win + R`** di keyboard.
2. Ketik **`shell:startup`** lalu tekan **Enter**.
3. Buat **shortcut** dari `arch-island-windows.exe` (atau dari aplikasi hasil installer di Start Menu), lalu pindahkan shortcut tersebut ke folder `Startup` yang baru terbuka.
4. Selesai! Arch Island otomatis muncul di tepi atas layar setiap kali kamu login Windows.

---

## Tutorial 5 — Preview UI di Linux (Tanpa Reboot ke Windows)

Karena frontend di `windows-tauri/dist/` adalah HTML/CSS/JS murni (tanpa bundler npm), kamu bisa langsung preview tampilannya di browser Linux:

```bash
cd windows-tauri/dist
python3 -m http.server 8080
```

Lalu buka `http://localhost:8080` di browser. Aplikasi otomatis mendeteksi mode **Browser Preview** dengan data musik/lirik mock sehingga seluruh tab, tema Mac/Arch, dan tombol lirik setengah layar bisa dicoba langsung.

---

## Tutorial 6 — Menguji `.exe` dari Arch Linux Memakai VM Windows 11

Jika tidak punya PC Windows kedua:

1. Install `qemu-desktop` + `virt-manager` (atau `virtualbox`).
2. Unduh ISO evaluasi Windows 11 resmi dari Microsoft.
3. Buat VM (minimal 4 GB RAM, 2 CPU, 50 GB disk).
4. Setelah masuk Windows 11, buka browser di VM → download artifact **`arch-island-windows`** dari tab **GitHub Actions** → jalankan!
5. Catatan: fitur berbasis hardware seperti **Wi-Fi SSID, Battery %, Bluetooth, dan Sleep** mungkin tidak aktif di dalam VM (normal).

---

## Troubleshooting

- **App tidak muncul / langsung menutup:** Pastikan **WebView2 Runtime** sudah terpasang dan terbaru.
- **Judul musik tidak muncul:** Pastikan player (Spotify, Chrome/Edge YouTube Music, VLC) sedang memutar lagu dan menampilkan popup kontrol media bawaan Windows (tekan tombol volume untuk mengecek apakah kotak media SMTC Windows muncul).
- **Lirik terlalu cepat / lambat:** Buka lirik (klik gambar album) lalu tekan tombol **`−`** atau **`+`** di bar kiri bawah untuk mengatur offset **`0.5s`**. Nilai otomatis tersimpan.
- **Sleep tidak jalan:** Arch Island otomatis mematikan Caffeine saat kamu klik konfirmasi Sleep. Pastikan tidak ada aplikasi lain (game / download manager) yang menahan sleep di Windows (`powercfg /requests`).
- **Ingin menghapus data tersimpan:** Hapus folder `%APPDATA%\arch-island\`.

---

## Roadmap Pengembangan Windows Berikutnya
- [ ] Cover album art asli dari SMTC thumbnail stream (`try_get_media_properties`)
- [ ] Slider volume master real-time via Core Audio / WASAPI (`windows` crate)
- [ ] Pengatur kecerahan layar (DXVA / WMI)
- [ ] Listener notifikasi Windows (`UserNotificationListener`) & popup di compact notch
- [ ] Screen recorder ringan (`ffmpeg -f gdigrab`)
