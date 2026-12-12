@echo off
setlocal EnableExtensions EnableDelayedExpansion

set "SCRIPT_DIR=%~dp0"
if "%SCRIPT_DIR:~-1%"=="\" set "SCRIPT_DIR=%SCRIPT_DIR:~0,-1%"
cd /d "%SCRIPT_DIR%"

set "BIN_PATH=%SCRIPT_DIR%\target\release\mirroring-monitor.exe"
if "%MIRRORING_DATA_DIR%"=="" set "MIRRORING_DATA_DIR=%SCRIPT_DIR%\data"
if "%HOST%"=="" set "HOST=0.0.0.0"
if "%PORT%"=="" set "PORT=2026"

echo [MIRRORING] Pre-flight system check (Windows)...

:: 1. Verify Rust toolchain
where cargo >nul 2>&1
if errorlevel 1 (
    echo [ERROR] Rust toolchain ^(rustc / cargo^) is not installed.
    echo Install Rust for Windows from: https://win.rustup.rs
    pause
    exit /b 1
)
where rustc >nul 2>&1
if errorlevel 1 (
    echo [ERROR] rustc was not found in PATH.
    pause
    exit /b 1
)

:: 2. Auto-detect if binary is missing or source files are newer than binary
set "NEED_COMPILE=0"
if not exist "%BIN_PATH%" (
    echo [CHECK] Release binary not found ^(fresh clone detected^).
    set "NEED_COMPILE=1"
) else (
    powershell -NoProfile -Command "$bin = (Get-Item '%BIN_PATH%').LastWriteTimeUtc; $newer = Get-ChildItem -Path '%SCRIPT_DIR%\src','%SCRIPT_DIR%\web','%SCRIPT_DIR%\Cargo.toml' -Recurse -File | Where-Object { $_.LastWriteTimeUtc -gt $bin } | Select-Object -First 1; if ($newer) { exit 1 } else { exit 0 }"
    if errorlevel 1 (
        echo [CHECK] Source changes detected since last build.
        set "NEED_COMPILE=1"
    )
)

if "%NEED_COMPILE%"=="1" (
    echo [BUILD] Compiling Rust binary in release mode...
    cargo build --release --manifest-path "%SCRIPT_DIR%\Cargo.toml"
    if errorlevel 1 (
        echo [ERROR] Cargo release build failed.
        pause
        exit /b 1
    )
    echo [BUILD] Compilation succeeded.
) else (
    echo [CHECK] Release binary is up-to-date.
)

:: 3. Verify primary admin account is initialized
"%BIN_PATH%" check-init >nul 2>&1
if errorlevel 1 (
    echo.
    echo [SETUP] Primary Admin account is not configured yet.
    echo         Launching initial setup...
    echo.
    set /p "INIT_USER=Primary Admin Username (e.g. admin): "
    if "!INIT_USER!"=="" set "INIT_USER=admin"

    :PROMPT_PASS
    for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "$p1 = Read-Host 'Primary Admin Password (min 4 chars)' -AsSecureString; $p2 = Read-Host 'Confirm Password' -AsSecureString; $b1 = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($p1)); $b2 = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($p2)); if ($b1.Length -lt 4) { Write-Output 'ERR_SHORT' } elseif ($b1 -ne $b2) { Write-Output 'ERR_MISMATCH' } else { Write-Output $b1 }"`) do set "INIT_PASS=%%P"

    if "!INIT_PASS!"=="ERR_SHORT" (
        echo [WARN] Password must be at least 4 characters.
        goto PROMPT_PASS
    )
    if "!INIT_PASS!"=="ERR_MISMATCH" (
        echo [WARN] Passwords do not match. Try again.
        goto PROMPT_PASS
    )

    "%BIN_PATH%" set-primary "!INIT_USER!" "!INIT_PASS!"
    if errorlevel 1 (
        echo [ERROR] Failed to configure primary admin.
        pause
        exit /b 1
    )
)

:: 4. Check if target port is free
netstat -ano -p TCP | findstr /R /C:":%PORT% .*LISTENING" >nul 2>&1
if not errorlevel 1 (
    echo [ERROR] Port %PORT% is already in use.
    echo Stop the existing process or run with another port: set PORT=2027 ^&^& run.bat
    pause
    exit /b 1
)

echo [READY] Starting Mirroring Monitor on http://%HOST%:%PORT%
"%BIN_PATH%"
