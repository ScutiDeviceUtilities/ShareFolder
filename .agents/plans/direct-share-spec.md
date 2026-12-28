# Direct share: spec

Status: approved 2026-12-27. Plan: [direct-share-plan.md](direct-share-plan.md).

ShareFolder becomes a Windows desktop app. One laptop hosts a folder, another joins it, and the files go straight between them over an encrypted connection. It replaces the PowerShell script that opens a Windows network share.

## Goals

- Share any folder from any drive, chosen at the moment of hosting.
- No account, password, server or cloud. The host accepts each person by hand.
- Show nearby hosts and requests on a radar.
- Browse the shared folder and transfer files inside the app.

## Not in this version

Connections over the internet, phones, chat, automatic folder sync, a drive in File Explorer, remembered laptops, more than one shared folder at a time, IPv6.

## Terms

| Term | Meaning |
|---|---|
| Host | The laptop that shares a folder |
| Guest | A laptop that joined, or asks to join |
| Session | From the start of hosting until it stops |
| Share root | The folder the host chose |

An app is host or guest, never both at once. Several guests can join one host. Guests never learn about each other.

## User flow

### Start
Two choices: **Host a connection** and **Join a host**.

### Host
1. Choose a folder with the Windows folder picker. A whole drive, the Windows folder, Program Files or the user's profile folder shows a warning that names what guests will reach. The host can continue.
2. The app checks the network (see "Network rules"), then the radar opens. It shows the folder, the address of this laptop and **Stop hosting**.
3. Only laptops that sent a request appear on the radar.
4. A press on one opens the request dialog: name, avatar, address, 6-digit code, access (**View only** selected, or **Full access**), **Accept** and **Decline**.
5. Accepted guests move to a **Connected** list. Each row has its access, its running transfers and **Disconnect**. The radar stays, so others can still ask.

### Join
1. The radar shows every host found on the network. **Connect by address** is there for networks that block discovery.
2. A press on a host sends the request. The guest sees the 6-digit code and "Waiting for <name>", with **Cancel**.
3. When accepted, the file browser opens. When declined, expired or failed, the radar returns with the reason.

Both people compare the code before the host accepts. Different codes mean that someone is between the laptops; the dialog says so in one sentence.

### Connected
- The guest sees the folder as a table: name, size, date changed. It has a path bar, sorting, refresh and multi-select.
- With Full access it also has upload, new folder, rename, move and delete.
- A press on a folder opens it. A press on a file opens its details with **Download** and **Open**.
- **Open** downloads the file first, then hands it to its Windows program.
- The host sees guests and transfers, and can change access at any time.
- Closing the window with someone connected or a transfer running asks first. Closing always ends the session. The app never stays in the tray.

## Access

| Action | View only | Full access |
|---|---|---|
| List, open, download | yes | yes |
| Upload, new folder, rename, move | no | yes |
| Delete | no | yes, to the Recycle Bin of the host |
| Replace an existing file | no | yes, after the guest confirms |

- The host checks access on every request and on every upload chunk. The guest's UI only mirrors it.
- A change to View only stops the uploads of that guest at once and removes their unfinished files.
- Disconnecting closes all connections of that guest and forgets their key.
- Delete never becomes permanent. If Windows would not use the Recycle Bin for an item, the app cancels the delete and says why.
- A replaced file goes to the Recycle Bin first, under the same rule.
- The share root itself cannot be renamed, moved or deleted.

## Architecture

Tauri 2: a Rust process does all network and file work, and the Vue UI runs in WebView2. The UI reaches Rust only through a fixed list of commands and events.

```
src/                   Vue UI, from ConsoleTemplate
  views/               ShareView (picks the screen), StartView, HostView, JoinView, FilesView, TransfersView, SettingsView
  radar/               RadarPanel.vue, RadarPerson.vue, radar-place.ts
  session/             RequestDialog.vue, GuestRow.vue, useSession.ts
  files/               parts of the file browser
  api/                 Tauri commands and events behind the template's Api interface
  ui/  shell/  lib/  styles/     from the template
src-tauri/src/
  discovery/           beacons: send, receive, expire
  link/                TLS, handshake, code, message framing
  host/                requests, guests, access rules
  app/                 session state, commands and events for the UI
  guest/               join and file requests
  files/               safe paths, listing, changes, Recycle Bin
  transfer/            queue, chunks, resume, progress
  platform/            network category, adapters, folder picker, known folders
  storage/             settings database
legacy/                the PowerShell script, until it is removed
```

Rust libraries: `tokio`, `rustls`, `rcgen` (certificates), `serde`, `rusqlite`, `windows`. The plan lists the versions.

## Network

### Discovery
- While hosting, the app sends a UDP multicast beacon to `239.255.77.17:26517` every second, on each allowed adapter.
- A beacon holds: protocol version, random session id, display name, avatar number, TCP port. It never holds the folder name or path.
- A guest drops a host 4 seconds after its last beacon. It takes the address from the packet, not from its content.
- Beacons are not trusted. They only fill the radar; identity comes from the code.
- Beacons over 512 bytes, with an unknown version or with invalid text are ignored. The guest keeps at most 50 hosts.

### Connection
- TCP port `26517`. If it is taken, hosting fails with a message that names the port.
- TLS 1.3 only, with a certificate on both sides. Each app makes a new key at every start and keeps it in memory only, so a laptop cannot be recognised later.
- The certificates are self-signed. TLS alone does not prove who is on the other side; the code does.
- One control connection per guest carries requests and answers. Each transfer uses its own TLS connection, so browsing stays quick during a large file.
- The host allows a transfer connection only when its certificate is the one of an accepted guest.
- Messages are JSON with a 4-byte length in front, 1 MiB at most. File data is binary, in chunks of 256 KiB.

### The 6-digit code
The code must stop someone who sits between the laptops with two separate TLS connections. A code made only from the TLS session is not enough, because an attacker could try many keys until both codes match. So both sides first fix a random value:

1. After the TLS handshake the guest makes a 32-byte random `Ng` and sends `SHA-256(Ng)`.
2. The host makes a 32-byte random `Nh` and sends it.
3. The guest sends `Ng`. The host checks it against the hash and closes the connection when it differs.
4. Both compute `HMAC-SHA-256(key = TLS exporter secret, data = "sharefolder-code-v1" + Nh + Ng)` and show the first 8 bytes, read as a number, modulo 1,000,000, always with 6 digits.

With step 3 the guest also sends its display name and avatar number, which the host checks like those in a beacon. The host shows a request only after step 3. An attacker then has one chance in a million for each request.

### Request limits
- A request expires after 60 seconds.
- After a decline or an expiry, the same address waits 30 seconds.
- One open request per address, at most 8 in total. More are refused as busy.
- TLS and the code steps must finish within 10 seconds.
- Until it is accepted, a guest can only wait or cancel. It gets no folder name and no file data.

### Network rules
- The host uses only physical adapters whose network is Private or Domain. With none, hosting is refused, with a button to the Windows network settings. The app never changes the category.
- If a network turns Public during a session, the session ends.
- VPN and virtual adapters are never used.
- A guest on a Public network can still connect by address. Finding hosts may not work there, and the page says so.
- The installer adds two inbound firewall rules for the app, one for TCP and one for UDP `26517`: Private and Domain profiles, local subnet only. Uninstalling removes them.

## Files

### Safe paths
These rules hold on the host for every request:
- A path arrives as a list of names relative to the share root, never as one string.
- A name is refused when it is empty, `.` or `..`, contains `\ / : * ? " < > |` or a control character, ends in a dot or space, or is a reserved Windows name such as `CON`.
- Symbolic links and junctions are listed as "link" and never followed. Cloud placeholders, such as those of OneDrive, are normal files.
- After opening an item, the app checks from the open handle that its final path is inside the share root. It works with that handle, so a swap between check and use has no effect.
- Errors sent to the guest never hold a full path of the host.

The guest applies the same name rules to everything the host sends before it writes to disk. A bad host must not be able to write outside the download folder.

The app runs without admin rights, so it reaches only what the signed-in Windows user can reach. An item without access shows as unavailable and does not stop the listing.

### Transfers
- Files and whole folders, in both directions, with progress, speed and cancel.
- Each guest has one queue and runs one transfer at a time.
- Data goes to a temporary `<name>.<random>.sharefolder-part` in the target folder. It gets its real name only when the size and SHA-256 match. Listings leave these files out.
- Free space is checked before the start.
- **Resume, downloads only:** after a lost connection the part file stays and the transfer shows as interrupted. After the host accepts the guest again and shares the same folder, **Continue** goes on from the last byte if size and change time are still the same. Otherwise it starts again. Matching uses the file's relative path, which the user confirms by pressing **Continue**.
- An interrupted upload is removed on the host and starts again.
- When a download name exists, the app adds a number: `report (2).pdf`. An upload with an existing name asks: replace, keep both or skip.
- Downloaded files get the Windows "from the internet" mark, so Windows warns before it runs a program from another laptop.
- A folder transfer continues past a failed file and lists the failures at the end.

## Settings and storage

SQLite database in `%APPDATA%\com.scutideviceutilities.sharefolder`:

| Value | Default |
|---|---|
| Display name | Windows computer name; 1 to 32 characters |
| Avatar | random one of the built-in set |
| Download folder | `Downloads\ShareFolder` |
| Interrupted downloads | empty; the user can clear them |

There are no secrets. The theme stays in the template's own storage. Settings also has **Check for updates**, which works as in the script: it reads the newest release from GitHub when pressed and downloads nothing. That is the only internet access of the app.

## UI

- Copy ConsoleTemplate and keep its header, sidebar, phone bar, theme and tokens. Navigation: **Share**, **Transfers**, **Settings**. The start, host, join and files screens are all under **Share**.
- Remove login, first-run setup, the account row and all example pages.
- Use the template's parts: `DataTable` and `usePicked` for files, `RowActions`, `AppDialog`, `ConfirmDialog`, `UserAvatar`, `StackList` and toasts, `press()` for actions, `InputGroup` with copy for the address.
- `RadarPanel` is new: two circles, a cross and a turning sweep, in the accent colour of the theme, not the blue of the example image. The sweep animates only `transform`.
- A person keeps the same place on the radar for the whole session. The place comes from the id and avoids overlap. It says nothing about distance, and the UI never claims so.
- The radar shows at most 12 people. More go in a list below it.
- Every person is a real button with name and avatar, reachable by keyboard. A new one is also announced to screen readers.
- Empty radar text: "Looking for hosts" or "Waiting for requests", with a hint after 10 seconds about the network and **Connect by address**.
- Names from other laptops are always shown as plain text. The page has a strict content security policy and loads nothing from the internet.
- Rules to follow: `scuti-stack/rules/ui-*.md` and the skills `ux-checks`, `mobile-ui`, `app-shell` and `action-feedback`.

## When something goes wrong

| Case | Result |
|---|---|
| Connection lost, or no answer for 10 seconds | Guest returns to the radar with the reason; interrupted downloads stay in Transfers |
| Host stops, sleeps or closes the app | Same as a lost connection. The host must start again after sleep |
| Share root disappears, such as an unplugged drive | Session ends, both sides see why |
| File changes during a download | Transfer fails with "File changed", with **Try again** |
| Disk full | Transfer stops, part file is removed, message names the drive |
| Different protocol versions | Request is refused; the message says which side is older |

## Installation and the old script

- Windows 11 only. One Inno Setup installer for all users: admin rights once, for the firewall rules. Both laptops need the app.
- The installer is not signed, so Windows SmartScreen warns the first time. The manual explains it.
- `run.bat` menu: start the app for development, build the installer, open the old script, quit. The Vite dev server uses port `26518`.
- The old script moves unchanged to `legacy/share-folder.ps1`. It is deleted only when the app works on both laptops and the user agrees.
- Before that, the manual tells users of the script how to close the share and remove the `FileTransfer` account.
- The release workflow changes to a Windows runner that builds the installer and its `.sha256` file.
- `.agents/AGENTS.md`, `README.md`, `docs/`, the release notes and the vault note change with the app. The rules for PowerShell 5.1, the share marker and the password go when the script goes.

## Tests

Automatic, small and close to the risky code:
- **Paths:** refused names, `..`, links and junctions that leave the root, on host and guest.
- **Access:** each action against View only, Full access, not accepted and disconnected; access lowered during an upload.
- **Code:** same code on both sides; different codes with a relay in between; a wrong `Ng` is refused.
- **Requests:** expiry, wait time, limits.
- **Transfers:** resume, changed file, wrong hash, name already used.
- **Messages and beacons:** too large, cut off, invalid.
- **Radar places:** stable, no overlap with 12 people.

By the user, on two laptops: find and join on Wi-Fi, connect by address, a file over 4 GB, Wi-Fi off during a download, every action in both access levels, delete on a USB drive, firewall rules after install and uninstall, a direct Ethernet cable.

## To prove first

These can change the design, so the plan starts with them:
1. **Recycle Bin:** Windows must tell the app before a delete whether the item will be recycled. If that is not reliable, delete is refused on every drive where it cannot be proven.
2. **Direct cable:** Windows may treat a cable between two laptops as an unidentified Public network. Then the host is refused until the user makes it Private. If Windows offers no simple way, the manual says a cable is not supported.
3. **Multicast** between the two real laptops on the home Wi-Fi.

## Done when

- Both laptops can host and join, and the flow above works on the home Wi-Fi.
- A guest with View only cannot change anything on the host, also with a modified app.
- Nothing outside the share root can be read or changed.
- After **Stop hosting**, port `26517` is closed and no beacon is sent.
