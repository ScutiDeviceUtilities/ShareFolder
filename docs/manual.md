# Manual

"Sharing laptop" is the one that runs `run.bat`. "Other laptop" is the one that connects to it.

## Open the folder

1. On the sharing laptop, double-click `run.bat` and approve the admin prompt.
2. Choose **1) Open**.
3. If your network is set to Public, the script asks to set it to Private. Answer `y` only on your own network. With `n`, the folder stays closed.
4. The first time, choose a password of at least 8 characters.

The script then shows the folder, its network address and the account name.

## Pass files

1. On the other laptop, type the address (`\\LAPTOP-NAME\Transfer`) in the address bar of File Explorer.
2. Sign in with the account name the script shows (`LAPTOP-NAME\FileTransfer`) and your password.
3. Copy files in or out. On the sharing laptop they are in the `Transfer` folder of your user folder.

## Close the folder

Choose **2) Close**. The files stay in the folder. A restart also closes it.

## Check for updates

Choose **4) Check for updates**. It asks GitHub for the newest version and shows the download address. To update, choose **2) Close**, then replace this folder with the one from the new ZIP. Your password and files stay.

## Problems

| Problem | What to do |
|---|---|
| The other laptop is not listed under **Network** | You do not need the list. Type the address in the address bar. |
| The address is not found | Use the IP address: `\\<IP>\Transfer`. Run `ipconfig` on the sharing laptop to get it. |
| Still no connection | Check that both laptops are on the same Wi-Fi and that it is not a guest network. A VPN can also block it. |
| "File and printer sharing is off" warning | Open **Settings > Network & internet > Advanced network settings > Advanced sharing settings**. Turn on File and printer sharing for Private networks. |
| The password is refused | Type the full account name, with the part before `\`. If you forgot the password, choose **3) Change password**. |
| An old password keeps being used | On the other laptop, open **Credential Manager > Windows Credentials** and remove the entry of the sharing laptop. |
| It worked before and is now gone | A restart closes the folder. Choose **1) Open** again. |
| "Another share" or "Another account" exists | Something else already uses the name `Transfer` or `FileTransfer`. The script does not touch it. Rename or remove it yourself. |

## Stay safe

- In **Advanced sharing settings**, turn off File and printer sharing for **Public** networks. The script does not change this.
- Close the folder before you take the laptop to another network.

## Remove everything

1. Choose **2) Close**.
2. Delete the account in PowerShell opened as administrator:

   ```powershell
   Remove-LocalUser -Name FileTransfer
   ```

3. Move your files out of the `Transfer` folder, then delete it and this project.
