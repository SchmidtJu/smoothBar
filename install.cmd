@echo off
rem Builds what is checked out and installs it for the current user.
rem A running Smooth is ended by the installer and started again as the new version.
setlocal
cd /d "%~dp0"
for /f "delims=" %%v in ('git log -1 "--format=%%h %%s"') do echo Building %%v

cargo build --release --locked -p smooth-shell --target-dir target || goto failed
target\release\smooth.exe --install || goto failed

echo Smooth is installed and running.
exit /b 0

:failed
echo.
echo Smooth was not installed.
pause
exit /b 1
