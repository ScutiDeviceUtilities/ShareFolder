# Technical notes

`run.bat` starts `src/share-folder.ps1`. The script asks for admin rights for every action except `status` and `update`.

| Item | Open | Close |
|---|---|---|
| SMB share `Transfer` | created: encrypted, temporary, change access for `FileTransfer` only | removed |
| Local account `FileTransfer` | created the first time, then enabled | disabled |
| Folder `%USERPROFILE%\Transfer` | created, modify access for `FileTransfer` | kept |
| Network category | set to Private after a yes | not changed back |
| Firewall | only checked | not changed |

- A separate account is used because Windows refuses network sign-in to an account without a password. It is in no group, so it is not an administrator.
- The share is made with `-Temporary`, so it does not survive a restart. The account stays enabled until the next Close.
- The share and the account carry the description `Made by share-folder.ps1`. The script stops when one with the same name lacks it.
- `update` is the only action that uses the internet. It reads the newest release from the GitHub API and downloads nothing.
- The Public network check covers physical adapters only. VPN adapters such as ZeroTier and Tailscale are not checked.
