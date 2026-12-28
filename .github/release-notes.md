Shares a folder directly between Windows 11 laptops on the same network, encrypted and without the internet. The host decides who joins and whether they may only look or also change files.

This is the first version of the app. It has not yet been tested between two real laptops.

## Install
Both laptops need the app.

1. Run `ShareFolder-Setup.exe`. It is not signed, so Windows may warn: choose **More info**, then **Run anyway**. When the app is already installed, Setup offers to update, repair, move or uninstall it.
2. On one laptop choose **Host a connection** and pick a folder.
3. On the other choose **Join a host** and press the host on the radar.
4. Check that both show the same 6-digit code, then accept on the host.

Coming from version 0.1, the script: see "From version 0.1" in the [manual](https://github.com/ScutiDeviceUtilities/ShareFolder/blob/main/docs/manual.md), which also covers problems and removal. To check the download, compare its SHA256 with `ShareFolder-Setup.exe.sha256`.
