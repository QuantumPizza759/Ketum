<p align="center">
  <img src="https://raw.githubusercontent.com/QuantumPizza759/Ketum/f017fe60d946494168f122a7bf33d9f823318c49/key-icon-vector-02%20(1).svg" width="128" alt="Ketum icon">
</p>

<h1 align="center">Ketum</h1>

<p align="center"><em>Keeps your secrets.</em><br>A fully local password and 2FA manager for Windows, written in Rust.</p>

> **Note:** This project is at an early stage and has not had an independent security audit. Try it out and keep backups before trusting it with real accounts.

## Features

- **Encrypted local vault:** no cloud, no account
- **2FA (TOTP):** live codes with a countdown
- **QR reading:** from a screenshot on the clipboard or from an image file
- **Password generator** with adjustable length and character types
- **Search and favorites**, plus fields for notes and recovery codes
- **Auto-lock** when idle or minimized
- **Clipboard protection:** timed clearing, excluded from Windows clipboard history and cloud clipboard
- **Encrypted backup** and restore
- **Multiple languages** (`.ini` files; Turkish and English included) and light/dark themes

## Security

| Topic | Method |
|---|---|
| Key derivation | Argon2id (64 MiB, 3 iterations) |
| Encryption | XChaCha20-Poly1305 |
| Storage | A single encrypted blob in SQLite |
| Master password | At least 12 characters |
| Failed attempts | Increasing delay (up to 32 s) |

**Limitations**

- A forgotten master password **cannot be recovered**.
- Memory wiping is best effort; the UI library may leave copies of text in memory.
- The app cannot protect you if your computer has malware or a keylogger.
- Passwords and 2FA secrets live in the same vault, so anyone who can open it gets both.

## Build

Requirements: Windows, [Rust](https://rustup.rs) and a C compiler (MSVC C++ Build Tools or MinGW).

```bat
cargo build --release
```

Or run `build.bat`. Output: `target\release\sifre_kasasi.exe`

## Usage

1. The app starts in Turkish. Choose **English** from the language menu on the lock screen.
2. Set a master password and create your vault.
3. Add an entry with **+ New**.
4. For 2FA, capture the QR code with `Win+Shift+S`, then click **Read QR from clipboard**.

The QR image contains the secret key, so delete it if it was saved to disk.

Data is stored in `%APPDATA%\SifreKasasi\`.

## Adding a language

Copy `%APPDATA%\SifreKasasi\lang\en.ini` (for example to `de.ini`), change `_name` and translate the text to the right of each `=`, save as UTF-8 and restart the app.
