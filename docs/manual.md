# Manual

The **host** shares a folder. A **guest** joins it. Both need ShareFolder, and any laptop can do either.

## Install

1. Download `ShareFolder-Setup.exe` from the [newest release](https://github.com/ScutiDeviceUtilities/ShareFolder/releases/latest) on both laptops.
2. Run it. Setup is not signed, so Windows may say "Windows protected your PC". Choose **More info**, then **Run anyway**. To check the file first, compare its SHA256 with `ShareFolder-Setup.exe.sha256`.
3. Approve the administrator prompt. Setup needs it for two firewall rules; the app itself runs without administrator rights.
4. Choose the folder and who gets the shortcuts.

To update, run the newer Setup and choose **Update**. The same Setup can repair the app, move it to another folder or uninstall it.

## Host a folder

1. Choose **Host a connection** and pick a folder on any drive. The app warns when the folder holds a lot, such as a whole drive or your profile.
2. Wait until a laptop appears on the radar, and press it.
3. Compare the 6-digit code with the one on the other laptop. **If the codes differ, decline**: someone is between the two laptops.
4. Choose the access and press **Accept**.

| Access | The guest can |
|---|---|
| **View only** (chosen at first) | look at and download files |
| **Full access** | also upload, make folders, rename, move and delete |

- You can change the access of each guest at any time. A change to View only stops an upload at once.
- What a guest deletes or replaces goes to your Recycle Bin. When Windows cannot use the Recycle Bin, as on most USB drives, the app refuses to delete.
- **Stop hosting** disconnects everyone. Sleep, a removed drive or a network that turns Public also ends it. Start it again afterwards.

## Join a host

1. Choose **Join a host** and press the host on the radar. The place on the radar says nothing about distance.
2. Read the code aloud or compare it, and wait for the host to accept. A request ends after 60 seconds.
3. If the host does not appear, choose **Connect by address** and type the address that the host shows.

## Transfers

- Downloads go to `Downloads\ShareFolder`. Change that in **Settings**. A file that exists there is never replaced: the new one gets a number.
- When an uploaded name exists on the host, the app asks: keep both, replace or skip.
- When the connection is lost, a download of a file stays in **Transfers** as interrupted. Join the same host again and press **Continue**. Uploads and whole folders start again.
- Windows treats downloaded files like files from the internet, and may warn before it opens a program.

## Problems

| Problem | What to do |
|---|---|
| The host does not appear on the radar | Both laptops must be on the same network. Guest Wi-Fi often hides devices from each other. Try **Connect by address**. |
| "No Private network is connected" | Press **Network settings**, open your network and set it to Private. Do this only on a network you trust. |
| The host cannot be reached by address | Run Setup again on the host and choose **Repair**: this restores the firewall rules. A VPN or another firewall can also block the connection. |
| "TCP port 26517 is already in use" | Close the other ShareFolder window, or the program that uses the port. |
| A different version is refused | Update the laptop that the message names. |
| Two laptops on one network cable | Windows often sees this as a Public network. Set it to Private, or use Wi-Fi. |

## Remove

Uninstall **ShareFolder** in Windows **Settings > Apps**. This also removes the firewall rules. Your downloads stay. Your settings stay too, in `%APPDATA%\com.scutideviceutilities.sharefolder` and `%LOCALAPPDATA%\com.scutideviceutilities.sharefolder`; delete both folders if you do not want them.

## From version 0.1

Version 0.1 was a script that shared a folder through Windows. The app does not use it. To remove what the script made:

1. Start the old script and choose **2) Close**.
2. Delete its account, in PowerShell opened as administrator:

   ```powershell
   Remove-LocalUser -Name FileTransfer
   ```

3. Move your files out of the `Transfer` folder in your user folder, then delete it and the script.
