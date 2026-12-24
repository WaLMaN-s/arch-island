# 🏝️ Island for Windows 10/11 (Branch `feat/windows`)

[![Windows 10/11](https://img.shields.io/badge/Windows_10%2F11-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://www.microsoft.com/windows)
[![Tauri v2](https://img.shields.io/badge/Tauri_2.0-FFC131?style=for-the-badge&logo=tauri&logoColor=black)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![WebView2](https://img.shields.io/badge/WebView2-Built--in-00A4EF?style=for-the-badge&logo=microsoftedge&logoColor=white)](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)

**Island (`feat/windows`)** adalah versi **Windows 10/11** dari Dynamic Island bergaya **NotchNook** yang menempel rata di tengah atas layar (`y = 0`), transparan, selalu di atas (*always-on-top*), dan mendukung dual tema **Glass** & **Dynamic Island (`#000000`)**.

> 🐧 Pengguna **Arch Linux + i3wm**? Silakan gunakan branch **`feat/native-gtk`** (Native Rust + GTK4 + Cairo).

---

## ⚡ Cara Download & Pasang (Tanpa Perlu Install Rust)

![Arch Island Windows — Install Guide](windows-tauri/docs/install-guide-windows.jpg)

1. Buka tab **Actions** di repo GitHub ini → pilih workflow **Windows Build (Tauri v2)**.
2. Klik build terbaru bertanda hijau ✅ pada branch **`feat/windows`**.
3. Scroll ke bawah ke bagian **Artifacts** → download **`arch-island-windows`**.
4. Ekstrak `.zip`, lalu jalankan salah satu:
   - **Portable:** `arch-island-windows.exe`
   - **Installer:** `Island_0.2.0_x64-setup.exe` (NSIS) atau `.msi`
5. Jika muncul peringatan biru **Windows SmartScreen** (*"Windows protected your PC"*), klik **More info** → **Run anyway** (wajar untuk app open-source tanpa sertifikat berbayar).

> Ingin panduan install lengkap, melewati SmartScreen, menyembunyikan taskbar Windows secara aman, dan autostart default? Baca **[windows-tauri/INSTALL_WINDOWS.md](windows-tauri/INSTALL_WINDOWS.md)**.
> Ingin build sendiri dari source code di Windows atau preview UI di browser Linux? Lihat **[windows-tauri/README.md](windows-tauri/README.md)**.

---

## 📖 Cara Penggunaan Sehari-hari

### 1. Compact Notch (Saat Tertutup)
- Muncul tipis di tengah atas layar (`y = 0`) menampilkan **ikon Island**, **tanggal**, **jam live**, **baterai**, dan badge aktif **`☕`** (Caffeine) / **`🔕`** (DND).
- **Klik notch** untuk membuka panel menu lengkap.

### 2. Menu & Tab Utama
| Tab | Fungsi & Cara Pakai |
|---|---|
| **⚙ Controls** | Lihat **CPU %**, **RAM %**, **Baterai %**; akses cepat `Wi-Fi` (SSID & sinyal asli), `Bluetooth`, `Display`, `Audio Output` (membuka `ms-settings:`); toggle **`☕ Caffeine`** (tahan layar tidak sleep saat nonton), **`🔕 DND`**, tombol **`🚀 Auto`** (autostart 1-klik), tombol **bulat tema (`●`)** (**Glass ↔ Black**), serta tombol volume **`-` / `Mute` / `+`**. |
| **♫ Music + Lirik Blur** | Otomatis mendeteksi lagu aktif dari Windows **SMTC** (Spotify, Chrome/Edge YouTube Music, Firefox, VLC). Kontrol `⏮` / `▶`/`⏸` / `⏭`. **Klik cover album** untuk membuka **lirik sinkron (`lrclib.net`)** berlatar blur ala `ytm-rs`. Tekan **`⛶`** untuk **mode lirik setengah layar** (menyembunyikan menu atas, tombol **`← Kembali`** tetap ada), dan gunakan **`−` / `0.0s` / `+`** jika lirik terlalu cepat/lambat. |
| **☑ Tasks** | Ketik tugas baru → tekan **Enter** atau **`+ Tambah`**. Klik teks tugas untuk centang selesai, klik **`✕`** untuk hapus. Tersimpan otomatis offline. |
| **🎓 Kuliah** | Pilih hari (**Senin–Sabtu**), isi nama mata kuliah & jam, lalu klik **`+`** untuk menambah jadwal atau **`✕`** untuk hapus. Tersimpan otomatis offline. |
| **📋 Clip** | Menampilkan riwayat **15 teks terakhir** dari clipboard Windows. Klik item mana pun untuk langsung disalin ulang (`Ctrl+V`). |
| **⏻ Power Menu** | Klik **`⏻`** di pojok kanan atas. Memakai konfirmasi **2-klik aman**: `Lock Screen`, `Sleep` (otomatis lepas Caffeine dulu), `Restart`, dan `Power Off`. |

### 3. Shortcut Keyboard
- **`←` / `→`** : Pindah antar tab (`Controls ↔ Music ↔ Tasks ↔ Kuliah ↔ Clip`)
- **`P`** : Buka **Power Menu** (`⏻`)
- **`Esc`** : Keluar dari mode lirik setengah layar, atau tutup kembali ke Compact Notch

---

## 🪟 Apakah Aman & Bagaimana dengan Taskbar Windows?

- **Aman 100%:** Tidak menyentuh file sistem (`System32`), tidak mematikan `explorer.exe`, dan tidak mengubah registry penting. Data pengguna hanya disimpan di `%APPDATA%\island\windows_state.json`.
- **Taskbar tetap normal:** Island berada di **tengah atas (`y = 0`)** dengan `skipTaskbar: true`, sehingga taskbar bawah Windows tidak terganggu dan ikon aplikasi tidak memenuhi taskbar.
- **Ingin taskbar bawah tidak terlihat?** Cara paling aman adalah mengaktifkan **Auto-Hide Taskbar** bawaan Windows:
  - **Windows 11:** Klik kanan taskbar → **Taskbar settings** → **Taskbar behaviors** → centang **Automatically hide the taskbar**.
  - **Windows 10:** Klik kanan taskbar → **Taskbar settings** → aktifkan **Automatically hide the taskbar in desktop mode**.

---

## 🚀 Autostart Saat Windows Nyala

1. Tekan **`Win + R`**.
2. Ketik **`shell:startup`** → **Enter**.
3. Taruh **shortcut** `arch-island-windows.exe` ke folder `Startup` tersebut (atau cukup klik **`🚀 Auto`** di tab Controls!).
4. Selesai — Island otomatis muncul setiap kali kamu login Windows.

---

## 📚 Dokumentasi Lengkap & Pengembangan

Lihat **[windows-tauri/README.md](windows-tauri/README.md)** untuk:
- Tutorial build manual di Windows 10/11 (`rustup` + VS Build Tools + WebView2)
- Cara preview UI langsung di browser Linux (tanpa reboot)
- Cara uji `.exe` dari Arch Linux memakai VM Windows 11
- Troubleshooting & roadmap fitur Windows berikutnya
