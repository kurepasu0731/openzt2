@echo off
setlocal
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0Start-TestPlay.ps1"
if errorlevel 1 echo Test launcher encountered an error.
pause
