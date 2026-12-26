@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0src\share-folder.ps1" %*
