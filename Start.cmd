@echo off
setlocal
cd /d "%~dp0" || exit /b 1
call Build.cmd player || goto :failed
start "" "target\release\Sealify.exe"
exit /b 0

:failed
echo Build failed. Check the errors above.
pause
exit /b 1
