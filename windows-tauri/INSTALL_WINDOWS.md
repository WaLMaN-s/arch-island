# Panduan Lengkap Install, Autostart & Sembunyikan Taskbar — Arch Island Windows

Panduan praktis langkah demi langkah untuk memasang **Arch Island (`feat/windows`)** di **Windows 10 / 11**, mengizinkan peringatan keamanan Windows, menyembunyikan taskbar bawaan dengan aman, dan menjadikannya aktif otomatis saat Windows menyala.

![Arch Island Windows — Install Guide](docs/install-guide-windows.jpg)

```mermaid
flowchart LR
  A["1. Download\narch-island-windows.zip"] --> B["2. Allow & Install\nMore info -> Run anyway"]
  B --> C["3. Launch & Auto\nCheck 'Run Arch Island'"]
  C --> D["4. Ready at Top\nNotch y=0 + Auto-hide taskbar"]
```

---

## 1. Download File dari GitHub Actions

> Pastikan workflow **`Windows Build (Tauri v2)`** di tab **Actions** sudah berstatus hijau ✅ sebelum mengunduh.

1. Buka repository **GitHub** → tab **Actions**.
2. Klik workflow **Windows Build (Tauri v2)** → pilih run terbaru di branch **`feat/windows`**.
3. Scroll ke bagian **Artifacts** → download **`arch-island-windows`**.
4. Ekstrak file **`arch-island-windows.zip`**. Di dalamnya ada 2 pilihan:
   - **Portable (disarankan untuk uji coba di laptop teman):** `arch-island-windows.exe`
   - **Installer (untuk pemakaian permanen):** `Arch Island_0.2.0_x64-setup.exe` (NSIS) atau `Arch Island_0.2.0_x64_en-US.msi`

### Alternatif: Build Sendiri dari Source Code
```powershell
git clone -b feat/windows https://github.com/WaLMaN-s/arch-island.git
cd arch-island\windows-tauri
cargo install tauri-cli --version "^2"
cargo tauri build
```
*(Membutuhkan **WebView2 Runtime**, **Visual Studio Build Tools — Desktop development with C++**, dan **Rust `rustup`**.)*

---

## 2. Cara Install & Melewati Notifikasi Izin Windows

### Opsi A — Mode Portable (Tanpa Install)
1. Double-click **`arch-island-windows.exe`**.
2. Tidak ada proses install dan tidak mengubah pengaturan Windows apa pun.

### Opsi B — Mode Installer (Permanen, Tanpa Ribet & Tanpa Admin)
1. Double-click **`Arch Island_0.2.0_x64-setup.exe`** (installer NSIS memakai mode `currentUser`, jadi **tidak meminta izin Admin/UAC**).
2. Ikuti wizard: **Next → Install**.
3. Di halaman **Finish**, centang **`Run Arch Island`** (sudah tercentang otomatis ✅) lalu klik **Finish** — aplikasi langsung jalan di tengah atas layar!
4. Aplikasi juga muncul di **Start Menu** sebagai **Arch Island**.

![Ilustrasi halaman akhir installer Arch Island Setup](docs/02-installer-finish-illustration.jpg)
*Ilustrasi UI Windows 11 — centang `Run Arch Island` lalu klik `Finish`.*

### Jika Muncul Peringatan Windows
- **Layar Biru SmartScreen (*"Windows protected your PC"*):**
  1. Klik **`More info`** (Info selengkapnya).
  2. Klik **`Run anyway`** (Tetap jalankan).
  > Ini normal untuk aplikasi open-source dari GitHub Actions yang belum memakai sertifikat *code signing* berbayar.

![Ilustrasi dialog Windows SmartScreen](docs/01-smartscreen-illustration.jpg)
*Ilustrasi UI Windows — klik `(1) More info` lalu `(2) Run anyway`.*
- **Popup UAC (*"Do you want to allow this app to make changes"*):** Klik **Yes** saat memasang installer.
- **Windows Defender / Antivirus memberi warning:** Laporkan pesannya (backend MVP saat ini masih memanggil PowerShell untuk membaca lagu SMTC & clipboard — jika ada antivirus sensitif, jangan matikan antivirus permanen di laptop teman).
- **App langsung tertutup / tidak muncul:** Install/update **Microsoft Edge WebView2 Runtime** dari situs resmi Microsoft:
  https://developer.microsoft.com/en-us/microsoft-edge/webview2/

---

## 3. Cara Menyembunyikan / Menonaktifkan Taskbar Windows (Aman)

> **PERINGATAN:** **JANGAN** mematikan taskbar dengan `taskkill /f /im explorer.exe`, karena perintah itu ikut mematikan **Desktop, ikon, wallpaper, File Explorer, dan tombol Windows**.

### Cara 1 — Auto-Hide Bawaan Windows (**Paling Aman & Direkomendasikan**)
Taskbar otomatis menghilang saat kamu bekerja/nonton dan hanya muncul kalau kursor diarahkan ke tepi bawah layar.
- **Windows 11:**
  1. Klik kanan area kosong taskbar → **Taskbar settings**.
  2. Buka **Taskbar behaviors**.
  3. Centang **Automatically hide the taskbar**.
- **Windows 10:**
  1. Klik kanan area kosong taskbar → **Taskbar settings**.
  2. Aktifkan **Automatically hide the taskbar in desktop mode**.

![Ilustrasi pengaturan Auto-Hide Taskbar Windows 11](docs/03-taskbar-autohide-illustration.jpg)
*Ilustrasi UI Windows 11 — aktifkan `Automatically hide the taskbar`, sementara Arch Island menempel di tengah atas (`y = 0`).*

### Cara 2 — Sembunyikan Taskbar Tanpa Mematikan `explorer.exe` (Win32 `SW_HIDE`)
Gunakan cara ini hanya jika ingin taskbar **benar-benar tidak terlihat** sama sekali (bisa dikembalikan kapan saja dalam 1 detik).

Buka **PowerShell** dan jalankan:

**Untuk menyembunyikan taskbar:**
```powershell
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Taskbar {
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls, string name);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
}
"@
[Taskbar]::ShowWindow([Taskbar]::FindWindow("Shell_TrayWnd", $null), 0)
```

**Untuk menampilkan kembali taskbar:**
```powershell
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Taskbar {
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls, string name);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
}
"@
[Taskbar]::ShowWindow([Taskbar]::FindWindow("Shell_TrayWnd", $null), 5)
```

> Catatan penting: Sebelum menyembunyikan taskbar permanen, ingat bahwa versi **Windows MVP** saat ini belum memiliki System Tray, daftar jendela aktif, atau toggle Wi-Fi/Bluetooth langsung (masih membuka `ms-settings:`). Gunakan tombol **`Win`**, **`Win + A`** (Quick Settings), dan **`Alt + Tab`** saat membutuhkannya.

---

## 4. Cara Menjadikan Arch Island Aktif Otomatis Saat Windows Nyala (1-Klik Tanpa Config!)

Arch Island **tidak** memaksa autostart sebelum kamu mengizinkannya. Ada **2 cara**:

### Cara A — 1-Klik di Dalam Aplikasi (Paling Mudah)
1. Buka notch Arch Island → tab **Controls**.
2. Klik tombol **`🚀 Auto`** di samping DND.
3. Selesai! Arch Island otomatis mendaftarkan dirinya ke `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (khusus user kamu, **tanpa Admin**) dan langsung aktif setiap kali Windows login. Klik lagi untuk mematikannya.

### Cara B — Manual via Folder Startup
1. Tekan **`Win + R`** di keyboard → ketik **`shell:startup`** → **Enter**.
2. Pindahkan shortcut `arch-island-windows.exe` ke folder `Startup` tersebut.

### Opsional: Otomatis Sembunyikan Taskbar Saat Login
Aktifkan **Auto-Hide Taskbar** (Bagian 3, Cara 1) — pengaturan itu permanen setelah restart tanpa perlu script tambahan.

---

## 5. Cara Mengembalikan Semua ke Default & Uninstall Bersih

1. **Tutup Arch Island:** Buka **Task Manager (`Ctrl + Shift + Esc`)** → cari **Arch Island / `arch-island-windows.exe`** → klik **End task**.
2. **Hapus Autostart (jika pernah dipasang):** Tekan `Win + R` → `shell:startup` → hapus shortcut Arch Island.
3. **Kembalikan Taskbar Windows:**
   - Jika pakai **Auto-Hide**: matikan kembali centang **Automatically hide the taskbar** di Taskbar settings.
   - Jika pakai **PowerShell `SW_HIDE`**: jalankan perintah `SW_SHOW` (`5`) di bagian 3, atau restart **Windows Explorer** dari Task Manager.
4. **Hapus Aplikasi & Data:**
   - **Portable:** hapus file `arch-island-windows.exe`.
   - **Installer:** **Settings → Apps → Installed apps → Arch Island → Uninstall**.
   - **Data tersimpan (opsional):** tekan `Win + R` → ketik `%APPDATA%\arch-island` → hapus folder tersebut.

---

## 6. Checklist Cepat Saat Tes di Laptop Teman

- [ ] Jalankan versi **Portable (`arch-island-windows.exe`)** dulu (tidak perlu install).
- [ ] Pastikan notch muncul rata di tengah atas layar (`y = 0`) & taskbar bawah tetap normal.
- [ ] Coba klik notch → cek tab **Controls** (CPU/RAM/Baterai/Wi-Fi, **Caffeine**, **DND**, dan **tombol bulat tema `●`**).
- [ ] Putar lagu di Spotify / Chrome YouTube Music → buka tab **Music** → klik cover album (**lirik blur**) → coba **`⛶` setengah layar** & **`← Kembali`**.
- [ ] Coba tab **Tasks**, **Kuliah**, **Clip**, dan **Power Menu (`⏻`)** (coba **Lock Screen** saja dulu agar aman).
- [ ] Setelah selesai, tutup lewat **Task Manager** dan hapus file `.exe` + `%APPDATA%\arch-island\` agar laptop teman bersih kembali.
