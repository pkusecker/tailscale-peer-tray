@echo off
setlocal
set "ROOT=%~dp0"
set "PATH=%ROOT%.tools\mingw;%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%ROOT%"
cargo build --release %*
if errorlevel 1 exit /b %errorlevel%
if not exist dist mkdir dist
copy /Y target\release\TailscalePeerTray.exe dist\TailscalePeerTray.exe >nul
echo Built %ROOT%dist\TailscalePeerTray.exe
