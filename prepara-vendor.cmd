@echo off
rem Scarica le librerie Rust del progetto (tutte le piattaforme) e le impacchetta in vendor.tar.gz
cd /d "%~dp0"
cargo vendor --versioned-dirs vendor > nul
if errorlevel 1 (echo ERRORE in cargo vendor & pause & exit /b 1)
tar -czf vendor.tar.gz vendor
echo Fatto: vendor.tar.gz pronto.
pause
