@echo off
rem Carga el entorno de Visual Studio Build Tools y compila el nucleo en Rust.
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat" -vcvars_ver=14.29 >nul
if errorlevel 1 (
  echo No se pudo cargar el entorno de Visual Studio Build Tools.
  exit /b 1
)
cargo build --release %*
