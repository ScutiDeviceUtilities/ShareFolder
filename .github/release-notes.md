Passes files between Windows 11 laptops on the same network through one shared folder that is open only while you need it.

## Install
Only the laptop that shares the folder needs this. There is no installer.

1. Download `ShareFolder.zip` and unpack it to a place of your own, for example Documents.
2. Double-click `run.bat` and approve the admin prompt. The script is not signed, so Windows may warn.
3. Choose **1) Open**. The first time, choose a password of at least 8 characters.
4. On the other laptop, type the address the script shows (`\\LAPTOP-NAME\Transfer`) in File Explorer. Sign in with the account name it shows and your password.
5. Choose **2) Close** when you are done. A restart also closes the folder.

Problems and removal: see the [manual](https://github.com/ScutiDeviceUtilities/ShareFolder/blob/main/docs/manual.md). To check the download, compare its SHA256 with `ShareFolder.zip.sha256`.
