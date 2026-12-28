# Technical notes

Tauri 2 app. Rust does all network and file work; the Vue pages only show the state and call a fixed list of commands (`src/api/api.ts`, `src-tauri/src/app/commands.rs`).

## Modules

| Folder in `src-tauri/src` | What it does |
|---|---|
| `app` | state of the session, commands and events for the pages, update check |
| `discovery` | beacons: send, receive, forget |
| `link` | TLS, message frames, the 6-digit code |
| `host` | requests, guests, access, answers |
| `guest` | join, questions to the host |
| `files` | names, safe paths, listing, changes, Recycle Bin |
| `transfer` | queue, sending, receiving, continuing |
| `platform` | network adapters, Windows folders |
| `storage` | settings database |

In `src/`, `api/demo.ts` plays the whole app in a browser without a second laptop.

## Network

- TCP and UDP port `26517`. The host listens only on physical adapters whose network is Private or Domain. VPN and virtual adapters are left out.
- **Finding:** the host sends a beacon every second to multicast `239.255.77.17`, TTL 1, with a random session id, name, colour and port. It never holds the folder name. Beacons are not trusted.
- **Connection:** TLS 1.3 with a certificate on both sides, new at every start of the app and kept in memory only. One connection carries questions and answers; each file has its own.
- Messages are JSON with a 4-byte length, 1 MiB at most. File data goes in chunks of 256 KiB at most.
- A ping goes every 3 seconds. After 10 seconds without a message the connection counts as lost.

### The 6-digit code

The certificates prove nothing by themselves, so the users compare a code:

1. The guest makes a random `Ng` and sends its SHA-256.
2. The host sends a random `Nh`.
3. The guest sends `Ng`; the host checks it against the hash.
4. Both show HMAC-SHA-256 over `Nh` and `Ng`, with a secret of the TLS session as key, as 6 digits.

The order matters. Both random values are fixed before either side can know the code, so someone in between has one chance in a million for each request.

Requests: one for each address and 8 in total, 60 seconds each, and a wait of 30 seconds after a decline.

## Files

- A path is a list of names below the shared folder, never one text. Names that Windows treats in a special way are refused.
- Only `ShareRoot::hold` turns such a list into a real path. It opens the item and checks from the open handle that it is where it should be. Links and junctions are never followed.
- The host checks the access for every question and during the whole upload.
- Deleted and replaced files go to the Recycle Bin. If Windows would delete for good, the app refuses.
- A file arrives under a temporary name ending in `.sharefolder-part`. It gets its real name when size and SHA-256 match.
- The guest checks names from the host in the same way before it writes.

## On the PC

| What | Where |
|---|---|
| Settings and interrupted downloads | SQLite: `%APPDATA%\com.scutideviceutilities.sharefolder\settings.db`. A damaged file is renamed to `settings.broken.db`. |
| Data of the page (theme) | `%LOCALAPPDATA%\com.scutideviceutilities.sharefolder` |
| Firewall | rules `ShareFolder (TCP)` and `ShareFolder (UDP)`: inbound, port `26517`, this program only, Private and Domain networks, local subnet |

Setup adds the two rules and the uninstaller removes them. The app never changes the firewall or the kind of network. Its only use of the internet is **Check for updates**, which reads the newest release from the GitHub API.

## Installer and release

`packaging/build.ps1` builds the app and then `dist\ShareFolder-Setup.exe` with `packaging/installer.iss` (Inno Setup). A pushed version tag does the same on GitHub and publishes Setup with its `.sha256`. The version stands in `package.json`; the release workflow takes it from the tag.
