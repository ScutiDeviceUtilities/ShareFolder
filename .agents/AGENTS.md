# ShareFolder

Tauri 2 app (Rust, Vue) that shares a folder directly between Windows 11 laptops. How it works: `docs/technical.md`.

- Only `ShareRoot::hold` turns names from the other side into a path. The guest checks names from the host in the same way.
- The host checks access for every request and during uploads. What the page shows or hides is never the protection.
- Nothing is ever deleted for good: Recycle Bin, or refuse.
- Do not reorder or shorten the code exchange in `link/code.rs`.
- The page never sends a full path to Rust. Folders and files come from the Windows pickers that Rust opens.
- Tests stay on loopback and never listen for hosts, or Windows Firewall asks the user. Only the user runs Setup, hosts on a real network, or changes the firewall or the kind of network.
- `src/api/api.ts`, `api/tauri.ts`, `api/demo.ts` and `app/commands.rs` change together.
- The version stands in `package.json` only. Never change `AppId` in `packaging/installer.iss`.
- `.github/release-notes.md`, `README.md` and `docs/manual.md` give the same install steps.
- `packaging/installer_existing.iss` is a copy shared with other projects: do not change it only here.
- `legacy/` is the old script. Do not change or run it; it goes when the app works on both laptops and the user agrees.
