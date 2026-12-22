@echo off
rem Builds "dist\AutoUpdate Launcher for Godot.exe" (needs Rust: https://rustup.rs)
cd /d "%~dp0"
rem your Windows user name stays out of the program
cargo build --release --bins --config "build.rustflags=['--remap-path-prefix=%USERPROFILE%=~','--remap-path-prefix=%CD%=.']" || exit /b 1
if not exist dist mkdir dist
target\release\assembler.exe target\release\kit.exe target\release\lanceur.exe "dist\AutoUpdate Launcher for Godot.exe"
