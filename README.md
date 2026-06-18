# OpenL1nked Desktop

OpenL1nked is a desktop application that allows you to connect your devices seamlessly. It can discover nearby devices on your local network, pair with them, and enables file and message sharing (leveraging the KDE Connect protocol).

## Features

- **Device Discovery:** Automatically scans your local network for nearby devices.
- **Seamless Pairing:** Send and receive pairing requests between devices easily.
- **KDE Connect Protocol:** Built to be compatible with the KDE Connect protocol for cross-platform support.
- **Modern UI:** A clean, responsive, glassmorphic interface to manage your connected devices.

## Tech Stack

- **Framework:** [Tauri v2](https://v2.tauri.app/)
- **Frontend:** Vanilla HTML, CSS, and [TypeScript](https://www.typescriptlang.org/)
- **Build Tool:** [Vite](https://vitejs.dev/)

## Development Setup

1. Install dependencies:
   ```bash
   npm install
   ```

2. Run the development environment:
   ```bash
   npm run tauri dev
   ```

3. Build for production:
   ```bash
   npm run tauri build
   ```

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
