# Panduan Kontribusi (Arch-dinamic / arch-island)

Terima kasih sudah tertarik berkontribusi pada **Arch-dinamic**!

## Aturan Branch & Pull Request
1. **Jangan push langsung ke branch `main`.** Semua perubahan wajib melalui **Pull Request (PR)**.
2. **Fork** repositori ini terlebih dahulu, lalu buat branch baru dari branch aktif (`feat/native-gtk` untuk versi Native GTK4 v2):
   ```bash
   git checkout -b fix/nama-perbaikan
   ```
3. Pastikan kode lolos kompilasi tanpa error:
   ```bash
   cargo check --manifest-path native-gtk/Cargo.toml
   cargo build --release --manifest-path native-gtk/Cargo.toml
   ```
4. Buka **Pull Request** ke repositori utama dan isi template PR dengan jelas.
5. PR hanya akan di-merge setelah:
   - Status check **CI (`Native GTK4 Check`)** lolos hijau.
   - Mendapat review & persetujuan dari maintainer (`@WaLMaN-s`).
