# Open and close one password-protected shared folder for passing files between PCs.
# Usage: run.bat [on|off|status|password]   (no argument: menu)
param(
    [ValidateSet('menu', 'on', 'off', 'status', 'password')][string]$Action = 'menu',
    [string]$Folder = (Join-Path $env:USERPROFILE 'Transfer')
)

$ErrorActionPreference = 'Stop'
$ShareName = 'Transfer'
$UserName = 'FileTransfer'
$Marker = 'Made by share-folder.ps1'
$Account = "$env:COMPUTERNAME\$UserName"

function Test-Admin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    ([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-OwnShare {
    $share = Get-SmbShare -Name $ShareName -ErrorAction SilentlyContinue
    if ($share -and $share.Description -ne $Marker) { throw "Another share named '$ShareName' exists. This script leaves it alone." }
    $share
}

function Get-OwnUser {
    $user = Get-LocalUser -Name $UserName -ErrorAction SilentlyContinue
    if ($user -and $user.Description -ne $Marker) { throw "Another account named '$UserName' exists. This script leaves it alone." }
    $user
}

function Read-NewPassword {
    $password = Read-Host "New password for $UserName (typed on the other laptop)" -AsSecureString
    if ($password.Length -lt 8) { throw 'Use at least 8 characters.' }
    $password
}

function Confirm-PrivateNetwork {
    $physical = (Get-NetAdapter -Physical).ifIndex
    $public = Get-NetConnectionProfile | Where-Object { $_.InterfaceIndex -in $physical -and $_.NetworkCategory -eq 'Public' }
    foreach ($network in $public) {
        $answer = Read-Host "'$($network.Name)' is set to Public. Is it your own network, and may I set it to Private? (y/n)"
        if ($answer -ne 'y') { throw 'Not opened: the network is Public.' }
        Set-NetConnectionProfile -InterfaceIndex $network.InterfaceIndex -NetworkCategory Private
    }
    $rule = Get-NetFirewallRule -Name 'FPS-SMB-In-TCP' -ErrorAction SilentlyContinue
    if ($rule -and $rule.Enabled -ne 'True') {
        Write-Warning 'File and printer sharing is off for Private networks. Turn it on in Advanced sharing settings.'
    }
}

function Close-Share {
    if (Get-OwnShare) { Remove-SmbShare -Name $ShareName -Force }
    if (Get-OwnUser) { Disable-LocalUser -Name $UserName }
}

function Open-Share {
    if (Get-OwnShare) { return }
    $user = Get-OwnUser
    Confirm-PrivateNetwork
    try {
        if (-not $user) {
            New-LocalUser -Name $UserName -Password (Read-NewPassword) -Description $Marker -PasswordNeverExpires -UserMayNotChangePassword | Out-Null
        }
        New-Item -ItemType Directory -Path $Folder -Force | Out-Null
        icacls $Folder /grant "${Account}:(OI)(CI)M" | Out-Null
        if ($LASTEXITCODE) { throw "Cannot set permissions on $Folder" }
        Enable-LocalUser -Name $UserName
        # Temporary: a restart also closes the share.
        New-SmbShare -Name $ShareName -Path $Folder -Description $Marker -ChangeAccess $Account -EncryptData $true -Temporary | Out-Null
    } catch {
        Close-Share
        throw
    }
}

function Set-SharePassword {
    if (-not (Get-OwnUser)) { throw 'Open the folder once first.' }
    Set-LocalUser -Name $UserName -Password (Read-NewPassword)
    Write-Host 'Password changed.'
}

function Show-Status {
    $share = Get-OwnShare
    if (-not $share) { Write-Host 'Shared folder: CLOSED'; return }
    Write-Host 'Shared folder: OPEN' -ForegroundColor Green
    Write-Host "  Folder here:      $($share.Path)"
    Write-Host "  On other laptop:  \\$env:COMPUTERNAME\$ShareName"
    Write-Host "  Sign in as:       $Account"
}

function Invoke-Action([string]$Name) {
    try {
        switch ($Name) {
            'on' { Open-Share; Show-Status }
            'off' { Close-Share; Show-Status }
            'password' { Set-SharePassword }
            'status' { Show-Status }
        }
    } catch {
        Write-Host "Failed: $($_.Exception.Message)" -ForegroundColor Red
    }
}

if ($Action -eq 'status') { Invoke-Action status; return }

if (-not (Test-Admin)) {
    $arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" $Action -Folder `"$Folder`""
    Start-Process powershell.exe -Verb RunAs -ArgumentList $arguments
    return
}

if ($Action -ne 'menu') {
    Invoke-Action $Action
    Read-Host 'Press Enter to close' | Out-Null
    return
}

$choices = @{ '1' = 'on'; '2' = 'off'; '3' = 'password' }
while ($true) {
    Write-Host ''
    Invoke-Action status
    Write-Host "`n  1) Open`n  2) Close`n  3) Change password`n  4) Quit`n"
    $choice = Read-Host 'Choose'
    if ($choice -eq '4') { return }
    if ($choices.ContainsKey($choice)) { Invoke-Action $choices[$choice] }
}
