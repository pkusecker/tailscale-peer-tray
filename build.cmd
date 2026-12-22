@echo off
setlocal
set CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe
if not exist "%CSC%" set CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe
if not exist "%CSC%" (
  echo Cannot find .NET Framework 4.x csc.exe
  exit /b 1
)

if not exist build mkdir build
if not exist dist mkdir dist
if not exist assets mkdir assets
if not exist docs mkdir docs

"%CSC%" /nologo /codepage:65001 /target:exe /optimize+ /out:build\IconPreview.exe /r:System.dll /r:System.Core.dll /r:System.Drawing.dll src\StatusModel.cs src\IconFactory.cs tests\IconPreview.cs || exit /b 1
build\IconPreview.exe docs assets\app.ico || exit /b 1

"%CSC%" /nologo /codepage:65001 /target:winexe /platform:anycpu /optimize+ /win32manifest:src\app.manifest /win32icon:assets\app.ico /out:dist\TailscalePeerTray.exe /r:System.dll /r:System.Core.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll /r:System.Web.Extensions.dll src\StatusModel.cs src\TailscaleClient.cs src\IconFactory.cs src\TrayApp.cs src\Program.cs || exit /b 1

"%CSC%" /nologo /codepage:65001 /target:exe /optimize+ /out:build\StatusTests.exe /r:System.dll /r:System.Core.dll /r:System.Web.Extensions.dll src\StatusModel.cs tests\StatusTests.cs || exit /b 1

echo Build OK: dist\TailscalePeerTray.exe
endlocal
