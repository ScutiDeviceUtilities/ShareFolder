# ShareFolder

Shares a folder directly between Windows 11 laptops on the same network. One laptop hosts a folder, others ask to join, and the host decides who gets in and what they may do. The connection is encrypted, and nothing goes over the internet.

## Install

Both laptops need the app. Get `ShareFolder-Setup.exe` from the [newest release](https://github.com/ScutiDeviceUtilities/ShareFolder/releases/latest) and run it. Setup is not signed, so Windows warns the first time.

## Use

1. On one laptop choose **Host a connection** and pick a folder.
2. On the other choose **Join a host** and press the host on the radar.
3. Check that both show the same 6-digit code, then accept on the host.

- [Manual](docs/manual.md): access, transfers, problems, removal
- [Technical notes](docs/technical.md): protocol, file safety, storage, firewall

## Develop

Needs [pnpm](https://pnpm.io), [Rust](https://rustup.rs) with the Visual Studio C++ build tools, and [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the installer.

`run.bat` is the menu: **1)** starts the app for development, **2)** builds `dist\ShareFolder-Setup.exe`, **3)** opens the old script that shared a Windows folder.

- Tests: `pnpm test` and `cargo test --manifest-path src-tauri/Cargo.toml`
- The pages alone, with made-up data: `pnpm dev`, then open http://localhost:26518
- Release: push a tag such as `v1.0.0`
