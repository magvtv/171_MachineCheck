@echo off
rem Double-click launcher for running machine-check from a USB stick.
rem Asks for Administrator rights, runs the read-only check, and saves the
rem report in reports\ on the stick. -NoProfile skips the machine's PowerShell profile.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0machine-check.ps1" -Save
echo.
pause
