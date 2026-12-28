# Direct share: implementation plan

**Goal:** a Tauri app with which one Windows laptop hosts a folder and others join it over a direct encrypted connection.

**Spec:** [direct-share-spec.md](direct-share-spec.md). Read it first; it wins over this plan when they differ.

**Shape:** Rust does all network and file work. It sends the UI a full snapshot of the session at every change. The Vue UI, from ConsoleTemplate, draws the snapshot and calls a fixed list of commands.

## How to work

- One agent runs the tasks in order and reports once at the end. No commit, branch, worktree, baseline run, full-suite run or review step between tasks.
- Tick the box of a task when its check passes.
- Each task has one check. Run only that. The first Rust build compiles Tauri and takes minutes: run `cargo build` once in the background in Task 1, so later test runs stay short.
- The code blocks fix the parts where a mistake is a security hole. Keep their logic. Adapt names where the pinned library version differs, from its page on docs.rs.
- Follow `scuti-stack/AGENTS.md`. Before Task 9 read all `scuti-stack/rules/ui-*.md`, `Templates/ConsoleTemplate/.agents/AGENTS.md` and the skills `ux-checks`, `mobile-ui`, `app-shell`, `action-feedback`.
- Never run the old script, change the firewall, or change a network category. The user does that.
- All paths below are relative to `DeviceUtilities/ShareFolder/`. `T/` is `Templates/ConsoleTemplate/`.

## Fixed values

| Value | Setting |
|---|---|
| Port, TCP and UDP | `26517` |
| Multicast group | `239.255.77.17`, TTL 1 |
| Vite dev port | `26518`, `strictPort: true` |
| Beacon | every 1 s, gone after 4 s, 512 bytes at most, 50 hosts at most |
| Request | expires after 60 s, waits 30 s after a decline or expiry, 1 per address, 8 in total |
| Handshake and code | 10 s |
| Ping | every 3 s; lost after 10 s without any message |
| JSON message | 1 MiB at most |
| Data chunk | 256 KiB at most |
| Listing | 500 entries a page |
| Protocol version | `1` |
| App identifier | `com.scutideviceutilities.sharefolder` |

Checked on 2026-12-27: cargo 1.100, Node 24 and the C++ build tools are on the main PC.

| Crate | Version | For |
|---|---|---|
| `tauri`, `tauri-build` | 2.13, 2.8 | app |
| `tauri-plugin-dialog`, `tauri-plugin-opener` | 2.9, 2.7 | pickers, open a file; called from Rust only |
| `tokio`, `tokio-util` | 1.55, newest 0.7 | async, `CancellationToken` |
| `rustls`, `tokio-rustls` | 0.23, 0.26 | TLS; features `ring`, `std`, no default features |
| `ring` | the version rustls uses | SHA-256, HMAC, random numbers |
| `rcgen` | 0.14 | certificate, feature `ring` |
| `socket2` | 0.6 | multicast |
| `serde`, `serde_json`, `thiserror` | 1, 1, 2 | messages, errors |
| `rusqlite` | 0.44 | settings, feature `bundled` |
| `windows` | 0.101 | Recycle Bin, network, file handles |
| `reqwest` | 0.13 | update check only; features `json` and the Windows TLS backend, no default features |
| `tempfile` | 3 | tests only |

npm: `@tauri-apps/api` 2.13 and `@tauri-apps/cli` 2.13 on top of the template's packages.

## Files

```
package.json  vite.config.ts  index.html  src/          UI
src-tauri/
  Cargo.toml  build.rs  tauri.conf.json  hooks.nsh  capabilities/main.json  icons/
  examples/probe.rs        thrown away in Task 13
  src/main.rs  lib.rs
  app/        state.rs  commands.rs  snapshot.rs
  discovery/  beacon.rs  hosts.rs  socket.rs
  link/       identity.rs  verifier.rs  frame.rs  message.rs  code.rs
  host/       requests.rs  guests.rs  access.rs  server.rs  answer.rs
  guest/      join.rs  client.rs
  files/      error.rs  names.rs  guard.rs  list.rs  change.rs  recycle.rs
  transfer/   send.rs  receive.rs  queue.rs  tree.rs  place.rs
  platform/   network.rs  folders.rs
  storage/    settings.rs
legacy/share-folder.ps1
```

Rust tests stand in a `#[cfg(test)] mod tests` in the file they cover. Tests across modules are in `src-tauri/tests/session.rs`.

---

### Task 1: Scaffold and probe

**Files:** move `src/share-folder.ps1` to `legacy/`; create `src-tauri/`, `src-tauri/examples/probe.rs`; change `.gitignore`, `run.bat`.

- [ ] Move the script unchanged with `git mv`. Its `version.txt` path (`..\version.txt`) still fits.
- [ ] Add `target/` and `src-tauri/gen/` to `.gitignore`.
- [ ] Create the Tauri project by hand, with a plain `index.html` for now. `src-tauri/src/lib.rs` lists the modules, `main.rs` has `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, so no terminal opens.
- [ ] `tauri.conf.json`:

```json
{
  "productName": "ShareFolder",
  "mainBinaryName": "ShareFolder",
  "version": "1.0.0",
  "identifier": "com.scutideviceutilities.sharefolder",
  "build": {
    "beforeDevCommand": "pnpm dev",
    "devUrl": "http://localhost:26518",
    "beforeBuildCommand": "pnpm build",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [{ "title": "ShareFolder", "width": 1100, "height": 760, "minWidth": 380, "minHeight": 560 }],
    "security": {
      "csp": "default-src 'self'; img-src 'self' data:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost; object-src 'none'; frame-src 'none'"
    }
  },
  "bundle": {
    "active": true,
    "targets": ["nsis"],
    "windows": { "nsis": { "installMode": "perMachine", "installerHooks": "./hooks.nsh" } }
  }
}
```

- [ ] `capabilities/main.json` gives window `main` only `core:default`. Pickers and opening files run in Rust, so the page gets no permission for them.
- [ ] `files/recycle.rs`, `pub fn recycle(path: &Path) -> Result<(), FileError>`. It runs on its own STA thread and works like this:
  1. Refuse with `NotRecyclable` unless `GetDriveTypeW` of the drive is `DRIVE_FIXED`.
  2. `IFileOperation` with `FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE | FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT`.
  3. An `IFileOperationProgressSink` whose `PreDeleteItem` returns `E_ABORT` when `dwFlags` lacks `TSF_DELETE_RECYCLE_IF_POSSIBLE`. All other methods return `S_OK`.
  4. In `PostDeleteItem`, an empty `psiNewlyCreated` means that the item is not in the Recycle Bin. Record it.
  5. Success only when `PerformOperations` worked, `GetAnyOperationsAborted` is false and an item was created in the bin.
- [ ] `platform/network.rs`:

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category { Public, Private, Domain }
pub struct Adapter { pub name: String, pub ip: Ipv4Addr, pub category: Category }
/// Physical adapters that are up and have an IPv4 address.
pub fn adapters() -> Result<Vec<Adapter>, NetworkError>;
```

  Use `GetAdaptersAddresses` for name, address and LUID; `GetIfEntry2` and its `HardwareInterface` flag for "physical"; `INetworkListManager::GetNetworkConnections` for the category, matched by adapter GUID. An adapter without a known category counts as Public.
- [ ] `examples/probe.rs`: a console menu with 1) show adapters, 2) send beacons, 3) listen for beacons, 4) recycle a file or folder given by path and say what happened.
- [ ] `run.bat` is a menu: 1) start the app, 2) build the installer, 3) old script, 4) quit. Item 1 runs `pnpm tauri dev`, item 2 `pnpm tauri build`, item 3 `legacy\share-folder.ps1`.
- [ ] Build in the background: `cargo build --manifest-path src-tauri/Cargo.toml --examples`.

**Check:** run menu item 1 of the probe, and item 4 on a new small file in the scratch folder. The adapters match Windows, and the file is in the Recycle Bin.

**Ask the user, and go on with Task 2 meanwhile.** Copy `probe.exe` to both laptops and try: beacons over Wi-Fi; beacons over a direct cable and its category; item 4 on a USB drive, on a file larger than the Recycle Bin limit, and with "Don't move files to the Recycle Bin" set.

| Result | Change |
|---|---|
| An item is deleted for good while the probe thought it would be recycled | Refuse that case before the call: read `NukeOnDelete` and `MaxCapacity` of the drive from the registry and compare the size. If it still fails, remove delete and replace from Full access and tell the user |
| Beacons do not arrive on Wi-Fi | Also send to the broadcast address of each adapter |
| Cable is Public with no simple way to change it | The manual says that a cable is not supported |

---

### Task 2: Safe names and paths

**Files:** `files/error.rs`, `files/names.rs`, `files/guard.rs`.

**Gives:**

```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, thiserror::Error)]
pub enum FileError { BadName, NotFound, NoAccess, NotAllowed, Exists, Link, NotRecyclable, DiskFull, Changed, Damaged, Other }

/// Names below the share root. Empty is the root itself. Deserialize goes through `parse`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct RelPath(Vec<String>);
impl RelPath {
    pub fn parse(parts: Vec<String>) -> Result<Self, FileError>;
    pub fn is_root(&self) -> bool;
    pub fn parent_and_name(&self) -> Result<(RelPath, &str), FileError>; // BadName for the root
    pub fn child(&self, name: &str) -> Result<RelPath, FileError>;
}
pub const PART: &str = ".sharefolder-part";
```

No error text holds a path. Map Windows errors to these values in one place, `impl From<io::Error> for FileError`.

- [ ] Name check:

```rust
fn check_name(name: &str) -> Result<(), FileError> {
    let bad = name.is_empty()
        || name == "." || name == ".."
        || name.encode_utf16().count() > 255
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        || name.to_ascii_lowercase().ends_with(PART)
        || is_device(name);
    if bad { Err(FileError::BadName) } else { Ok(()) }
}

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") { return true }
    let Some(rest) = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")) else { return false };
    let mut digits = rest.chars();
    matches!((digits.next(), digits.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}
```

  `parse` also refuses more than 64 names.
- [ ] Path guard. The final path of an open handle must be exactly root + names. This refuses links, junctions and short names (`PROGRA~1`) at any depth in one comparison:

```rust
pub struct ShareRoot { path: PathBuf, _hold: File }     // path = final path of the handle, `\\?\` form
pub struct Held { pub file: File, pub path: PathBuf }   // `path` stays valid while this lives

impl ShareRoot {
    pub fn open(folder: &Path) -> Result<Self, FileError>;
    pub fn hold(&self, rel: &RelPath) -> Result<Held, FileError> {
        let path = rel.0.iter().fold(self.path.clone(), |p, name| p.join(name));
        let file = OpenOptions::new()
            .read(true)
            // Without FILE_SHARE_DELETE nobody can rename or replace it, or a folder above it, meanwhile.
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)?;
        if file.metadata()?.file_type().is_symlink() { return Err(FileError::Link) }
        if final_path(&file)? != path { return Err(FileError::Link) }
        Ok(Held { file, path })
    }
}
```

  `final_path` uses `GetFinalPathNameByHandleW`. Cloud placeholders are not "symlinks" here, so they work.
- [ ] Rule for all later code: only `ShareRoot::hold` turns a `RelPath` into a path. A new item is made inside a held parent folder.

**Tests:** each refused name of the spec, `COM¹`, `con.txt`, `a:b`, a part name, 65 levels; good names with spaces, dots inside, emoji. In a temp folder: a normal file; a junction to outside; a junction to another folder inside; a file below a junction (all links refused); renaming a folder fails while something below it is held. Make junctions with `cmd /c mklink /J`.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml files::`

---

### Task 3: Listing and changes

**Files:** `files/list.rs`, `files/change.rs`.

**Gives:**

```rust
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry { pub name: String, pub kind: Kind, pub size: u64, pub modified: i64 } // Unix ms
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind { File, Folder, Link, Unavailable }
#[derive(Serialize, Deserialize)]
pub struct Page { pub entries: Vec<Entry>, pub next: Option<String> }

pub fn list(root: &ShareRoot, path: &RelPath, after: Option<&str>) -> Result<Page, FileError>;
pub fn create_folder(root: &ShareRoot, path: &RelPath) -> Result<(), FileError>;
pub fn rename(root: &ShareRoot, from: &RelPath, to: &RelPath) -> Result<(), FileError>;
pub fn delete(root: &ShareRoot, path: &RelPath) -> Result<(), FileError>;
```

- [ ] `list` sorts by lowercase name, then name, and returns at most 500 entries after `after`. It leaves out part files. An entry whose details cannot be read is `Unavailable`. A name that `check_name` refuses is `Unavailable` too, because no request can reach it.
- [ ] `rename` also moves. It holds both parent folders and checks the source with `hold`, then drops the hold on the source only. It calls `MoveFileExW` with flags `0`: `std::fs::rename` would replace an existing file. A move into itself is refused.
- [ ] `delete` holds the parent and checks the item with `hold`, then drops the hold on the item only and calls `recycle`.
- [ ] The root is refused by `rename` and `delete`.
- [ ] These functions block. Async callers use `tokio::task::spawn_blocking`.

**Tests:** 501 files make two pages without a gap or repeat; part files stay hidden; rename onto an existing file gives `Exists` and changes nothing; change of case only (`a.txt` to `A.txt`) works; the root is refused. No automatic test for the Recycle Bin: it would fill the user's bin.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml files::`

---

### Task 4: Encrypted link and code

**Files:** `link/*`.

**Gives:**

```rust
pub type PeerId = [u8; 32];                       // SHA-256 of the certificate
pub struct Identity { /* certificate and key, memory only */ }
impl Identity {
    pub fn new() -> Result<Self, LinkError>;
    pub fn acceptor(&self) -> tokio_rustls::TlsAcceptor;
    pub fn connector(&self) -> tokio_rustls::TlsConnector;
}
pub async fn read_message<T: DeserializeOwned>(r: &mut (impl AsyncRead + Unpin)) -> Result<T, LinkError>;
pub async fn write_message(w: &mut (impl AsyncWrite + Unpin), m: &impl Serialize) -> Result<(), LinkError>;
pub async fn read_chunk(r: &mut (impl AsyncRead + Unpin), buf: &mut Vec<u8>) -> Result<usize, LinkError>; // 0 = end
pub async fn write_chunk(w: &mut (impl AsyncWrite + Unpin), data: &[u8]) -> Result<(), LinkError>;
```

Both kinds start with a 4-byte big-endian length. Check the length against the limit before reserving memory.

- [ ] `identity.rs`: TLS 1.3 only on both sides, the `ring` provider, a random subject name, no session tickets or resumption, a client certificate is required.
- [ ] `verifier.rs`: one type `AnyCertificate` for `ServerCertVerifier` and `ClientCertVerifier`. It accepts any certificate, **but must check the handshake signature**. Without that check anybody could show a copied certificate of an accepted guest:

```rust
fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct)
    -> Result<HandshakeSignatureValid, rustls::Error> {
    rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
}
```

  `verify_tls12_signature` returns an error. `supported_verify_schemes` comes from the provider.
- [ ] `message.rs`, serde enums. Those whose variants hold data get `#[serde(tag = "type")]`; `Access`, `IfExists` and `Ending` stay plain text, as `api.ts` expects:

```rust
pub enum Hello { Control { version: u16, commit: [u8; 32] }, Transfer { version: u16, start: TransferStart } }
pub enum HostHello { Nonce { nonce: [u8; 32], name: String, avatar: u8 }, Refused { why: Refusal } }
pub struct Reveal { pub nonce: [u8; 32], pub name: String, pub avatar: u8 }
pub enum Decision { Accepted { folder: String, access: Access }, Refused { why: Refusal } } // folder: its name only
pub enum Refusal { Version { host: u16 }, Busy, Wait { seconds: u64 }, Declined, Expired, Stopped, NotAccepted }
pub enum ToHost { Ask { id: u32, what: Ask }, Ping, Leave }
pub enum Ask { List { path: RelPath, after: Option<String> }, CreateFolder { path: RelPath },
               Rename { from: RelPath, to: RelPath }, Delete { path: RelPath } }
pub enum ToGuest { Answer { id: u32, result: Answer }, Access { access: Access }, Ended { why: Ending }, Ping }
pub enum Answer { Page(Page), Done, Failed { error: FileError } }
pub enum Ending { Stopped, Disconnected, FolderGone, NetworkPublic }
pub enum Access { ViewOnly, Full }
pub struct Stamp { pub size: u64, pub modified: i64 }
pub enum TransferStart { Download { path: RelPath, from: u64, expect: Option<Stamp> },
                         Upload { path: RelPath, size: u64, exists: IfExists } }
pub enum IfExists { Refuse, Replace, KeepBoth }
pub enum Ready { Go { stamp: Stamp }, Failed { error: FileError }, Refused { why: Refusal } }
pub enum End { Complete { sha256: [u8; 32] }, Failed { error: FileError } }
pub enum Stored { Done { name: String }, Failed { error: FileError } }
```

  An internally tagged enum cannot hold a list in a tuple variant; `Answer::Page` holds a struct, so it works. The host reads `version` first from a small struct, so another version gets a clear refusal, not a parse error.
- [ ] `code.rs`. The order of the messages is the protection, so do not change it:

```rust
const LABEL: &[u8] = b"EXPORTER-sharefolder-code-v1";

pub fn commit(nonce: &[u8; 32]) -> [u8; 32] { sha256(nonce) }

pub fn code(secret: &[u8; 32], host: &[u8; 32], guest: &[u8; 32]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let tag = hmac::sign(&key, &[b"sharefolder-code-v1".as_slice(), host, guest].concat());
    let number = u64::from_be_bytes(tag.as_ref()[..8].try_into().unwrap());
    format!("{:06}", number % 1_000_000)
}
```

  `secret` is `export_keying_material([0u8; 32], LABEL, None)` of the finished connection. `guest_code(stream, commit_nonce, me)` and `host_code(stream, commit, me)` do the exchange of the spec. The host compares `commit(reveal.nonce)` with the first message and closes when it differs. Each random value is used once.
- [ ] Names from the other side: `clean_name` removes control and text-direction characters, trims, cuts at 32 characters, and gives "Unknown" when nothing is left. An avatar number out of range becomes 0.

**Tests:** over a `tokio::io::duplex` pair: both sides get the same code; a relay with two TLS connections gives two different codes, with fixed random values so the test never fails by chance; a wrong revealed value is refused; a TLS 1.2 client and a client without certificate are refused; a client that shows the certificate of another without its key is refused; lengths over the limit are refused; a cut message is an error; `clean_name`.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml link::`

---

### Task 5: Discovery

**Files:** `discovery/*`.

**Gives:**

```rust
pub struct Beacon { pub v: u16, pub id: String, pub name: String, pub avatar: u8, pub port: u16 }
pub struct SeenHost { pub id: String, pub name: String, pub avatar: u8, pub address: SocketAddrV4 }
pub struct HostList { /* id -> host and time */ }
impl HostList {
    pub fn seen(&mut self, packet: &[u8], from: Ipv4Addr, now: Instant) -> bool; // true when the list changed
    pub fn expire(&mut self, now: Instant) -> bool;
    pub fn hosts(&self) -> Vec<SeenHost>;
}
pub async fn announce(beacon: Beacon, adapters: Vec<Ipv4Addr>, stop: CancellationToken) -> Result<(), LinkError>;
pub async fn listen(adapters: Vec<Ipv4Addr>, on_change: impl Fn(Vec<SeenHost>) + Send, stop: CancellationToken) -> Result<(), LinkError>;
```

- [ ] The id is 32 hex characters. Key the list by id **and** sender address, so nobody can take over the entry of another host.
- [ ] `announce` uses one socket per adapter with `IP_MULTICAST_IF` set to it. `listen` binds `0.0.0.0:26517` with address reuse and joins the group on each adapter.
- [ ] If Task 1 showed that multicast fails, also send to the broadcast address.

**Tests:** `HostList` with given times: appears, updates its name, goes after 4 s; 513 bytes, wrong version, bad text and bad id are ignored; host 51 is ignored; the same id from another address is a second entry.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml discovery::`

---

### Task 6: Hosting

**Files:** `host/*`.

**Gives:**

```rust
pub fn allowed(access: Access, ask: &Ask) -> bool;      // List: always. Everything else: Full only

pub struct RequestBook { /* open requests and waiting addresses */ }
impl RequestBook {
    pub fn open(&mut self, from: IpAddr, now: Instant) -> Result<u32, Refusal>;
    pub fn close(&mut self, id: u32, wait: bool, now: Instant); // wait: declined or expired
}

pub struct HostSession { /* handle; dropping it stops everything */ }
impl HostSession {
    pub async fn start(options: HostOptions, events: mpsc::Sender<HostEvent>) -> Result<Self, HostError>;
    pub fn answer(&self, request: u32, accept: Option<Access>); // None declines
    pub fn set_access(&self, guest: u32, access: Access);
    pub fn disconnect(&self, guest: u32);
    pub async fn stop(self, why: Ending);
}
pub struct HostOptions { pub folder: PathBuf, pub name: String, pub avatar: u8, pub addresses: Vec<SocketAddrV4> }
pub enum HostEvent { Asked(RequestInfo), Gone(u32), Joined(GuestInfo), Left(u32), Transfer(TransferInfo), Ended(Ending) }
pub struct RequestInfo { pub id: u32, pub name: String, pub avatar: u8, pub address: Ipv4Addr, pub code: String }
pub struct GuestInfo { pub id: u32, pub name: String, pub avatar: u8, pub address: Ipv4Addr, pub access: Access }
```

- [ ] `HostSession` listens on each allowed adapter address, never on `0.0.0.0`. A port in use gives `HostError::PortInUse`.
- [ ] Limit the connections before TLS too: at most 32 unfinished ones, 4 per address. All steps up to `Reveal` share the 10 s limit.
- [ ] A control connection takes these steps: TLS, `Hello`, version check, `RequestBook::open`, the code, `Asked`, wait for the host, `Decision`, loop. While it waits, a closed connection removes the request.
- [ ] An accepted guest is stored under its `PeerId` with a `watch::Sender<Access>` and a `CancellationToken`. Remove it when its control connection ends. That token cancels its transfers.
- [ ] A transfer connection is allowed only when its `PeerId` is stored now. Otherwise answer `NotAccepted`. One transfer at a time per guest.
- [ ] `answer.rs` reads the current access for **each** request, checks `allowed`, then calls the functions of Task 3. Run the requests of one guest one after another.
- [ ] A watch task ends the session when the share root cannot be read, or when its adapter disappeared or became Public (check every 5 s). It also ends when the wall clock jumped more than 15 s between two 1 s ticks, which means the laptop slept.

**Tests:** `RequestBook` with given times: second request of an address, ninth request, expiry, wait and its end. `allowed` for each `Ask` and both levels.

In `tests/session.rs`, on `127.0.0.1` with a free port and a raw client: no file answer before acceptance; accept, then list; View only refuses each change; access lowered applies to the next request; after `disconnect` a transfer connection is refused; a transfer with an unknown certificate is refused.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml host:: && cargo test --manifest-path src-tauri/Cargo.toml --test session`

---

### Task 7: Joining

**Files:** `guest/*`.

**Gives:**

```rust
pub struct JoinStep { pub code: String, pub name: String, pub avatar: u8 }
pub async fn join(to: SocketAddrV4, me: Me, on_code: impl FnOnce(JoinStep), cancel: CancellationToken)
    -> Result<GuestSession, JoinError>;
pub struct Me { pub name: String, pub avatar: u8 }
pub enum JoinError { Refused(Refusal), Unreachable, Cancelled, Broken }

impl GuestSession {                               // Clone; shares one connection
    pub async fn ask(&self, what: Ask) -> Result<Answer, SessionLost>;
    pub async fn open_transfer(&self, start: TransferStart) -> Result<TransferStream, SessionLost>;
    pub fn access(&self) -> Access;
    pub fn events(&self) -> broadcast::Receiver<GuestEvent>; // Access(Access), Ended(Option<Ending>)
    pub async fn leave(&self);
}
```

- [ ] Use one `Identity` for the whole app run. A transfer connection must show the same certificate as the control connection, and the guest must check that the `PeerId` of the host is the one from the control connection.
- [ ] Answers are matched by id. All open questions fail at once when the connection ends.
- [ ] Check every name in a `Page` with `RelPath::child`; drop bad ones. The host may be hostile.
- [ ] `join_address` accepts an IPv4 address with an optional port. Default `26517`.

**Tests**, added to `tests/session.rs`: join, accept, list through `GuestSession`; decline, expiry with a short test limit, cancel; host stops and the guest gets the reason; a silent host counts as lost (short test limit); a transfer to a host with another certificate is refused; a host that sends `..\evil` as a name gets it dropped.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml --test session`

---

### Task 8: Transfers

**Files:** `transfer/*`.

**Gives:**

```rust
pub enum Direction { Download, Upload }
pub enum TransferState { Waiting, Running, Done, Interrupted, Cancelled, Failed { error: FileError } }
pub struct TransferInfo { pub id: u32, pub direction: Direction, pub name: String, pub guest: Option<u32>,
    pub state: TransferState, pub done: u64, pub total: u64, pub speed: u64, pub failures: Vec<Failure> }
pub struct Failure { pub path: String, pub error: FileError }
pub struct Queue;                                 // guest side, one worker
impl Queue {
    pub fn download(&self, items: Vec<(RelPath, Kind)>);
    pub fn upload(&self, items: Vec<UploadItem>, into: RelPath);
    pub fn cancel(&self, id: u32);
    pub fn resume(&self, id: u32);                // Interrupted downloads: Continue
    pub fn retry(&self, id: u32);
}
pub struct UploadItem { pub source: PathBuf, pub name: String, pub exists: IfExists }
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String; // "report (2).pdf"
```

- [ ] One stream does this: `TransferStart`, `Ready`, chunks, an empty chunk, `End`; for an upload also `Stored`.
- [ ] `receive.rs` is shared by both directions:
  1. Check free space (`GetDiskFreeSpaceExW`), then create `<name>.<8 hex>.sharefolder-part` with `create_new`.
  2. Hash while writing. Stop when more bytes arrive than announced.
  3. Flush, compare size and SHA-256, close, then move to the final name without replacing.
  4. A cancelled, failed or disconnected upload removes its part file. A guard with `Drop` does it.
- [ ] Host, download: compare `Stamp` before and after sending; a difference gives `Changed`. With `from` over 0, read and hash the file from its start but send only from `from`. A different `expect` starts at 0, and `Ready` tells the stamp.
- [ ] Host, upload: check access before **each** chunk and once more before the final move. `Refuse` with an existing name gives `Exists`. `Replace` recycles the old file directly before the move; if that is refused, keep the old file and fail. `KeepBoth` uses `free_name`.
- [ ] Guest, resume: hash the part file first, then go on after its last byte. A stamp that changed starts again from 0. Store open downloads (relative path, part path, target, stamp) in the database, so **Continue** also works after a restart of the app.
- [ ] A lost connection makes the running download `Interrupted` and leaves the waiting ones in the queue as `Interrupted`.
- [ ] `tree.rs`: a folder is one transfer. Walk it with `list` or on the local disk, make the folders, move the files one by one, collect failures and go on. Skip links on both sides. The choice for an existing top folder holds for all files below it.
- [ ] `place.rs`: an existing target name in the download folder gets a number, for a folder only its top name. After a download write the stream `Zone.Identifier` with `[ZoneTransfer]\r\nZoneId=3\r\n`. Ignore an error when the file system has no streams.
- [ ] Progress goes out at most 5 times a second.

**Tests**, in `tests/session.rs` with small files: download and upload with the same content; empty file; resume from the middle gives the same content; resume of a changed file starts again; a wrong hash leaves no final file; more bytes than announced are refused; access lowered during an upload stops it and leaves no part file; `Exists` and `KeepBoth`; a folder with one unreadable file finishes and lists it; the mark of the internet is there. Unit test for `free_name`: no extension, `.gitignore`, `a.tar.gz` becomes `a.tar (2).gz`, number 2 taken.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml transfer:: && cargo test --manifest-path src-tauri/Cargo.toml --test session`

---

### Task 9: UI base from the template

**Files:** copy from `T/`: `index.html`, `env.d.ts`, `tsconfig*.json`, `vite.config.ts`, `package.json`, `pnpm-workspace.yaml` and `src/`. Read `Templates/ConsoleTemplate/AGENTS.md` first.

- [ ] Do not copy `dist`, `node_modules`, `.git` or the template's own docs.
- [ ] Delete `src/items`, `services`, `reports`, `runs`, `keys`, `gallery`, `templates`, `playground`, `charts` and their views, tests, demo files and styles that nothing uses. Delete parts of `ui/` and `lib/` that nothing imports at the end of Task 12, not now.
- [ ] Remove login, setup, `signedIn`, `needsSetup`, `signOut`, `sessionEnded`, `http.ts` and the sign-out rows in `ShellSidebar.vue` and `MoreView.vue`. Keep the theme row. The router only sets the title and handles `onError`. Change `router.test.ts`: every navigation item has a page; an unknown address opens "Page not found".
- [ ] `app.config.ts`: name `ShareFolder`, key `sharefolder`, `HOME = '/share'`, `PROFILE = undefined`, navigation **Share**, **Transfers**, **Settings**. Set the title and the theme key in `index.html` too. Add the icons `share` and `transfer` in the style of the others.
- [ ] `vite.config.ts`: port `26518`, `strictPort: true`. Run `pnpm install`.
- [ ] `src/api/api.ts`:

```ts
export type Access = 'ViewOnly' | 'Full'
export interface Person { id: string; name: string; avatar: number }
export interface JoinRequest extends Person { address: string; code: string }
export interface Guest extends Person { address: string; access: Access }
export type Session =
  | { mode: 'idle'; reason?: string }
  | { mode: 'hosting'; folder: string; addresses: string[]; requests: JoinRequest[]; guests: Guest[] }
  | { mode: 'looking'; hosts: Person[]; publicNetwork: boolean; reason?: string }
  | { mode: 'waiting'; host: Person; code?: string }
  | { mode: 'joined'; host: Person; folder: string; access: Access }
export interface Entry { name: string; kind: 'File' | 'Folder' | 'Link' | 'Unavailable'; size: number; modified: number }
export interface Page { entries: Entry[]; next: string | null }
export interface Transfer { id: number; direction: 'Download' | 'Upload'; name: string; guest?: string
  state: 'Waiting' | 'Running' | 'Done' | 'Interrupted' | 'Cancelled' | 'Failed'
  error?: string; done: number; total: number; speed: number; failures: { path: string; error: string }[] }
export interface Settings { name: string; avatar: number; downloads: string }
export interface Picked { folder: string; warning?: string }
export interface UploadPlan { id: number; names: string[]; conflicts: string[] }
export type Conflict = 'Replace' | 'KeepBoth' | 'Skip'

export interface Api {
  session(): Promise<Session>
  onSession(show: (session: Session) => void): () => void
  transfers(): Promise<Transfer[]>
  onTransfers(show: (transfers: Transfer[]) => void): () => void
  onCloseAsked(ask: () => void): () => void
  quit(): Promise<void>
  pickFolder(): Promise<Picked | null>
  startHosting(): Promise<void>            // the folder picked last; Rust keeps the path
  stopHosting(): Promise<void>
  answer(request: string, access: Access | null): Promise<void>
  setAccess(guest: string, access: Access): Promise<void>
  disconnect(guest: string): Promise<void>
  startLooking(): Promise<void>
  stopLooking(): Promise<void>
  join(host: string): Promise<void>
  joinAddress(address: string): Promise<void>
  cancelJoin(): Promise<void>
  leave(): Promise<void>
  list(path: string[], after?: string): Promise<Page>
  createFolder(path: string[]): Promise<void>
  rename(from: string[], to: string[]): Promise<void>
  remove(path: string[]): Promise<void>
  download(items: { path: string[]; kind: Entry['kind'] }[], open?: boolean): Promise<void>
  pickUpload(kind: 'files' | 'folder', into: string[]): Promise<UploadPlan | null>
  upload(plan: number, choices: Record<string, Conflict>): Promise<void>
  cancelTransfer(id: number): Promise<void>
  resumeTransfer(id: number): Promise<void>
  retryTransfer(id: number): Promise<void>
  clearInterrupted(): Promise<void>
  openDownloads(): Promise<void>
  settings(): Promise<Settings>
  saveSettings(settings: Settings): Promise<void>
  pickDownloads(): Promise<string | null>
  checkUpdate(): Promise<{ current: string; newest: string; isNew: boolean }>
  openReleasePage(): Promise<void>
  openNetworkSettings(): Promise<void>
}
```

- [ ] `demo.ts` plays all states with made-up people and files, so the UI can be seen in a normal browser. `main.ts` takes it only with `import.meta.env.DEV` and without `__TAURI_INTERNALS__`.
- [ ] `src/session/useSession.ts` and `src/session/useTransfers.ts`: one shared value each, first from `session()` or `transfers()`, then from the event.

**Check:** `pnpm exec vitest run src/router.test.ts && pnpm build`

---

### Task 10: Commands

**Files:** `app/*`, `storage/settings.rs`, `platform/folders.rs`, `src/api/tauri.ts`.

- [ ] `app/state.rs` holds one mode at a time (idle, hosting, looking, waiting, joined) behind a `tokio::sync::Mutex`. A change of mode stops the old one first. `snapshot.rs` makes the JSON of `Session` and `Transfer`. After each change emit `session` or `transfers`.
- [ ] `commands.rs`: one thin command for each function of `Api`, with the same meaning. Errors are short sentences for the user, without a path. `src/api/tauri.ts` maps them with `invoke` and `listen`.
- [ ] The page never gives Rust a full path. Folders and files for hosting, upload and the download folder come from pickers in Rust. `saveSettings` ignores `downloads`; only `pickDownloads` changes it.
- [ ] `folders.rs`: `warning(path)` names what guests would reach for a drive root, Windows, Program Files, the user's profile, or a folder that holds one of them.
- [ ] Check the network before hosting. Without an allowed adapter return the reason; the page shows **Network settings**, which opens `ms-settings:network`.
- [ ] `download(..., open = true)` opens the finished file with the opener plugin, and only a file that this transfer wrote.
- [ ] Window close: with a guest, a host or a running transfer, call `prevent_close` and emit `close-asked`. `quit` ends the session and exits. Otherwise just stop.
- [ ] `settings.rs`: SQLite at the app data folder, tables `setting(key, value)` and `interrupted(...)`. Check names with `clean_name`. A damaged database is renamed to `settings.broken.db` and a new one is made.
- [ ] `checkUpdate` reads `https://api.github.com/repos/ScutiDeviceUtilities/ShareFolder/releases/latest` with a generic `User-Agent` and a 15 s limit, only on a press.

**Tests:** `warning` for each case; settings are saved and read; a damaged file gives defaults; version compare `1.10.0` over `1.9.0`; snapshot JSON of each mode has the field names of `api.ts`.

**Check:** `cargo test --manifest-path src-tauri/Cargo.toml -- app:: storage:: platform::`, then `pnpm build`

---

### Task 11: Start, radar and requests

**Files:** `src/views/ShareView.vue`, `StartView.vue`, `HostView.vue`, `JoinView.vue`; `src/radar/RadarPanel.vue`, `RadarPerson.vue`, `radar-place.ts`; `src/session/RequestDialog.vue`, `WaitDialog.vue`, `AddressDialog.vue`, `GuestRow.vue`, `CodeDigits.vue`.

- [ ] `ShareView` is the route `/share`. It shows the view of the current mode, so the address never disagrees with the session.
- [ ] `StartView`: two large cards, **Host a connection** and **Join a host**, side by side, below each other on narrow windows. A press on Host opens the picker, then the warning dialog if there is one, then hosts.
- [ ] `radar-place.ts`, positions as fractions from the centre:

```ts
/** The same id keeps its place while it stays. `taken` are the places already in use. */
export function placeFor(id: string, taken: Place[]): Place {
  let seed = 2166136261
  for (const char of id) seed = Math.imul(seed ^ char.codePointAt(0)!, 16777619) >>> 0
  const free = SLOTS.filter((slot) => !taken.includes(slot))
  return free[seed % free.length]
}
export interface Place { x: number; y: number }
const ring = (count: number, radius: number, turn: number): Place[] => Array.from({ length: count }, (_, i) => {
  const angle = (i / count + turn) * 2 * Math.PI
  return { x: radius * Math.cos(angle), y: radius * Math.sin(angle) }
})
/** 4 inside and 8 outside: 12 people never overlap. */
export const SLOTS = [...ring(4, 0.42, 0.125), ...ring(8, 0.8, 0.0625)]
```

  `RadarPanel` keeps a map from id to place and frees it when the person goes. Person 13 and later stand in a list below.
- [ ] `RadarPanel` props: `people: Person[]`, `label: string`, `empty: string`; event `press: [id: string]`. The circles, cross and sweep are decoration (`aria-hidden`). The sweep is a `conic-gradient` in `--accent` that turns with `transform: rotate`, 4 s a turn. The radar is a square that fits the free width and height. On the smallest window (380 px) the parts keep a 44 px hit area and long names are cut, with the full name in the tooltip.
- [ ] `RadarPerson`: a button with `UserAvatar` and the name. The avatar number picks one of 8 colours from tokens. A new person is announced once in a polite live region.
- [ ] `HostView`: folder name, address in an `InputGroup` with copy, **Stop hosting**, radar, list **Connected**. A press on a person opens `RequestDialog`: code in large digits, "Check that the other laptop shows the same code. If not, decline.", choice cards for access with **View only** selected, **Accept** (focused) and **Decline**. When the request ends meanwhile, the dialog closes with a toast.
- [ ] `GuestRow`: avatar, name, access as `SelectMenu`, its running transfer, disconnect icon with a confirmation.
- [ ] `JoinView`: radar, **Connect by address**, a note when the network is Public. `WaitDialog` shows the code and **Cancel**. The reason of a failed join is an `AlertBox` above the radar.
- [ ] Empty text and the hint after 10 seconds as in the spec.

**Tests:** 12 ids get 12 different places at least 0.3 apart; the same id gets the same place; `RequestDialog` sends `ViewOnly` when nothing is changed and `null` on Decline; a name such as `<img src=x onerror=alert(1)>` is shown as text.

**Check:** `pnpm exec vitest run src/radar src/session`

---

### Task 12: Files, transfers and settings

**Files:** `src/views/FilesView.vue`, `TransfersView.vue`, `SettingsView.vue`; `src/files/useFolder.ts`, `file-text.ts`, `NameDialog.vue`, `ConflictDialog.vue`, `MoveDialog.vue`; `src/transfers/TransferRow.vue`.

- [ ] `useFolder`: path, entries, loading, error, refresh, next page. An answer for a folder the user already left is dropped.
- [ ] `FilesView`: host name and access badge, **Leave**, path as crumbs, `DataTable` with name, size and date, sort by a `SelectMenu`, `usePicked` for several. Folders stand first. A press opens a folder or the details of a file. Links and unavailable items show why they do not open. Large folders load page by page with **Show more**.
- [ ] Sorting covers the loaded entries. When more pages exist, a change of the sort order loads the rest first, so the order is right.
- [ ] With Full access also: upload files, upload folder, new folder, rename, move, delete. With View only they are not on the page at all. When access changes, a toast says so and open edit dialogs close.
- [ ] Delete asks first and says "Goes to the Recycle Bin of <host>".
- [ ] `ConflictDialog` asks per name: **Keep both** (selected), **Replace** or **Skip**, with one choice for all.
- [ ] `TransfersView`: running, waiting and finished rows with progress, speed, cancel, **Continue**, **Try again** and the list of failures. The host sees the transfers of its guests without these actions. An empty state explains what shows here.
- [ ] `SettingsView`: name (1 to 32 characters), avatar as chips, download folder with **Change** and **Open**, interrupted downloads with **Clear**, theme, version with **Check for updates**. A newer version shows **Open download page**.
- [ ] The dialog for `close-asked` stands in `App.vue`: "Close ShareFolder?", what stops, **Close** and **Stay**.
- [ ] Now delete the parts of `ui/`, `lib/` and `styles/` that nothing imports.
- [ ] Look at every state with `demo.ts` in the built-in browser, light and dark, at 1100, 768 and 380 px, with a 200-character file name without spaces.

**Tests:** `FilesView` with View only has no write action, with Full access it has; an answer for an old folder is dropped; sizes and dates as text; `ConflictDialog` gives a choice for each name.

**Check:** `pnpm exec vitest run src/files src/views src/transfers && pnpm build`

---

### Task 13: Installer, documents and release

**Files:** `src-tauri/hooks.nsh`, `.github/workflows/release.yml`, `.github/release-notes.md`, `README.md`, `docs/manual.md`, `docs/technical.md`, `.agents/AGENTS.md`; delete `src-tauri/examples/probe.rs`.

> Built differently: Tauri's stock installer cannot ask what `scuti-stack/rules/installers.md` wants, so `packaging/installer.iss` (Inno Setup) replaces `hooks.nsh`. The rules it adds are the same.

- [ ] `hooks.nsh`. Windows needs one rule for each protocol. Deleting first keeps an update from adding a second pair:

```nsis
!macro REMOVE_RULES
  nsExec::Exec 'netsh advfirewall firewall delete rule name="ShareFolder (TCP)"'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall delete rule name="ShareFolder (UDP)"'
  Pop $0
!macroend

!macro ADD_RULE PROTOCOL
  nsExec::Exec 'netsh advfirewall firewall add rule name="ShareFolder (${PROTOCOL})" dir=in action=allow program="$INSTDIR\ShareFolder.exe" protocol=${PROTOCOL} localport=26517 profile=private,domain remoteip=localsubnet'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONEXCLAMATION "The firewall rule could not be added. Other laptops may not find this one."
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro REMOVE_RULES
  !insertmacro ADD_RULE TCP
  !insertmacro ADD_RULE UDP
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro REMOVE_RULES
!macroend
```

- [ ] App icon from one SVG in `assets/`, with `pnpm tauri icon`.
- [ ] `release.yml`: `windows-latest`, pnpm and Rust, set the version from the tag in `tauri.conf.json`, `pnpm tauri build`, then publish the setup file and its `.sha256`. Drop `version.txt` and the ZIP. The app reads its version from Tauri.
- [ ] `docs/manual.md`: install on both laptops (with the SmartScreen warning), host, join, compare the code, access, transfers, problems (guest Wi-Fi, Public network, VPN, port in use, cable by the result of Task 1), remove. Also how to leave the old script: **2) Close**, then `Remove-LocalUser -Name FileTransfer`.
- [ ] `docs/technical.md`: modules, protocol, code exchange, path rules, database, firewall rules.
- [ ] `.agents/AGENTS.md`: replace the rules of the script. Keep one line for `legacy/`: do not change or run it. Keep these as rules: only `ShareRoot::hold` makes paths; access is checked on the host for every request; never delete for good; do not reorder the code exchange; the page never sends a full path; the release text stays in step with the manual.
- [ ] `README.md` and `release-notes.md` stay short and match the manual.
- [ ] Update `Brain/Projects/ShareFolder.md` with the `project-sync` skill. Its folder is out of date too: the project is in `DeviceUtilities/ShareFolder`.

**Check:** `pnpm tauri build` in the background makes the setup file. Do not install it; the user does.

---

## Test by the user

Install the setup file on both laptops, then:

1. Host on one and join from the other, over Wi-Fi. Both show the same code. Then swap the roles.
2. Accept with View only: browse, open, download. No way to change anything.
3. Change to Full access: upload, new folder, rename, move, replace, delete. Look in the Recycle Bin of the host.
4. Change back to View only during an upload.
5. Download a file over 4 GB. Turn Wi-Fi off in the middle, join again, press **Continue**.
6. Connect by address.
7. Host a folder on a USB drive: delete is refused. Unplug it: the session ends.
8. Set the network to Public: hosting is refused.
9. Close the window during a transfer.
10. Look at the two firewall rules, uninstall, and check that they are gone.

When all pass and the user agrees, delete `legacy/` and its `run.bat` item.
