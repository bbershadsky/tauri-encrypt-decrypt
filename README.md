# Tauri + React + Split & Encrypt

This app combines the **encryptor** and **splitter** Go tools with a Tauri + React frontend. Use the dropzone to select or drop a file; it will be split into chunks and encrypted with AES-256-GCM.

## Build the splitter (required)

The app runs the splitter binary to split and encrypt files. Build it once before running the app:

```bash
# From project root (tauri-app)
cd splitter
go build -o splitter.exe ./cmd/splitter
# On Windows, put the binary where the app can find it:
# Option A: copy to project root (tauri-app/splitter.exe)
copy splitter.exe ..
# Option B: or copy next to the Tauri dev executable (e.g. target/debug/splitter.exe)
```

On macOS/Linux:

```bash
cd splitter
go build -o splitter ./cmd/splitter
cp splitter ..
```

The app looks for the splitter binary in:

1. The same directory as the running app (e.g. `target/debug/` when developing)
2. `splitter/target/splitter[.exe]` or project root `splitter[.exe]`

## Run the app

```bash
bun install
bun run tauri dev
```

Use the dropzone: **click** to open a file picker, or **drop** a file (files over 50 MB when dropped should be selected via the file picker instead). Set the chunk size in MB, then the file is split and each chunk is encrypted. The encryption key is saved next to the output; keep it safe for merging and decryption.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
