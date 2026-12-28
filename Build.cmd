@echo off
setlocal
cd /d "%~dp0" || exit /b 1
if not "%~2"=="" goto :usage
if /i "%~1"=="--help" goto :help
if "%~1"=="/?" goto :help
if not "%~1"=="" if /i not "%~1"=="all" if /i not "%~1"=="player" goto :usage

set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
if exist ".tools\node-v24.24.0-win-x64\node.exe" set "PATH=%CD%\.tools\node-v24.24.0-win-x64;%PATH%"
for %%T in (node.exe npm.cmd cargo.exe) do (
  where.exe /q %%T || (
    echo Missing %%T. Install Node.js 24 with npm and Rust MSVC, then reopen the terminal. 1>&2
    exit /b 1
  )
)

if not exist "App\node_modules\.bin\vite.cmd" (
  call npm.cmd --prefix App ci --include=dev || exit /b 1
)

echo Building Sealify...
set "CARGO_TARGET_DIR=%CD%\target"
set "CARGO_BUILD_TARGET="
call npm.cmd --prefix App run release || exit /b 1
if not exist "target\release\Sealify.exe" (
  echo Missing target\release\Sealify.exe. Check the Cargo target configuration. 1>&2
  exit /b 1
)
echo Player: "%CD%\target\release\Sealify.exe"
if /i "%~1"=="player" exit /b 0

echo Building installer...
call BuildSetup.cmd -Player "target\release\Sealify.exe" || exit /b 1
echo Installer: "%CD%\target\release\SealifySetup.exe"
exit /b 0

:usage
echo Usage: Build.cmd [all^|player] 1>&2
exit /b 2

:help
echo Build.cmd         Build the Windows player and installer.
echo Build.cmd player  Build only the player.
echo Output: target\release
exit /b 0
