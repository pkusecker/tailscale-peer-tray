@echo off
setlocal
call "%~dp0build.cmd" || exit /b 1
build\StatusTests.exe tests\fixtures
endlocal
