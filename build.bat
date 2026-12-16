@echo off
cd /d "%~dp0"
where cargo >nul 2>nul || (echo Rust is not installed: https://rustup.rs & pause & exit /b 1)
cargo build --release
if errorlevel 1 (pause & exit /b 1)
echo Ready: target\release\sifre_kasasi.exe
pause
