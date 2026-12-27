# ShareFolder

Opens and closes one password-protected Windows shared folder for passing files between PCs.

- `run.bat` is the menu; the code is in `src/share-folder.ps1`. Every action must be in the menu.
- It must run on Windows PowerShell 5.1 with no extra modules.
- Closed is the safe state: when opening fails, close everything again.
- Change only the share and the account that carry the script's marker description.
- Never open the share while a physical network is set to Public.
- Never print, log or save the password.
- `status` and `update` are read-only and need no admin rights. The other actions change Windows settings: do not run them, let the user do it.
- A pushed version tag (`v0.1.1`) runs `.github/workflows/release.yml`, which publishes `ShareFolder.zip` and its `.sha256` file. The release text is `.github/release-notes.md` plus the changelog of GitHub; keep its steps in step with `docs/manual.md`. It also writes `version.txt` into the ZIP, which `update` compares with the newest release. A new top-level file that users need must be added to the `git archive` line there.
