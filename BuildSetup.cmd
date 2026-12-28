@echo off
setlocal
cd /d "%~dp0" || exit /b 1
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist ".tools\node-v24.24.0-win-x64\node.exe" set "PATH=%CD%\.tools\node-v24.24.0-win-x64;%PATH%"
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File Installer\Build.ps1 %*
if errorlevel 1 (
  echo Setup build failed. Check the errors above.
  exit /b 1
)
