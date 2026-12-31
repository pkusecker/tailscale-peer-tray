@echo off
setlocal
set "ROOT=%~dp0"
set "PATH=%ROOT%.tools\mingw;%USERPROFILE%\.cargo\bin;%PATH%"
cd /d "%ROOT%"
cargo test --all-targets
