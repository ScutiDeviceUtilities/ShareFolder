@echo off
setlocal
cd /d "%~dp0"
if not "%~1"=="" (call :run %1 & exit /b)
:menu
echo.
echo   1^) Start ShareFolder for development
echo   2^) Build the installer
echo   3^) Quit
echo.
set "CHOICE="
set /p "CHOICE=Choose: "
if "%CHOICE%"=="3" exit /b
if "%CHOICE%"=="1" call :run dev
if "%CHOICE%"=="2" call :run build
goto menu
:run
if "%~1"=="dev" call pnpm install && call pnpm tauri dev
if "%~1"=="build" powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0packaging\build.ps1"
exit /b
