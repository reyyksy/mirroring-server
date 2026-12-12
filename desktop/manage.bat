@echo off
setlocal EnableExtensions EnableDelayedExpansion

set "SCRIPT_DIR=%~dp0"
if "%SCRIPT_DIR:~-1%"=="\" set "SCRIPT_DIR=%SCRIPT_DIR:~0,-1%"
cd /d "%SCRIPT_DIR%"

set "BIN_PATH=%SCRIPT_DIR%\target\release\mirroring-monitor.exe"
if "%MIRRORING_DATA_DIR%"=="" set "MIRRORING_DATA_DIR=%SCRIPT_DIR%\data"

where cargo >nul 2>&1
if errorlevel 1 (
    echo [ERROR] Rust toolchain ^(rustc/cargo^) is not installed.
    echo Install Rust for Windows from: https://win.rustup.rs
    exit /b 1
)

set "NEED_COMPILE=0"
if not exist "%BIN_PATH%" (
    set "NEED_COMPILE=1"
) else (
    powershell -NoProfile -Command "$bin = (Get-Item '%BIN_PATH%').LastWriteTimeUtc; $newer = Get-ChildItem -Path '%SCRIPT_DIR%\src','%SCRIPT_DIR%\web','%SCRIPT_DIR%\Cargo.toml' -Recurse -File | Where-Object { $_.LastWriteTimeUtc -gt $bin } | Select-Object -First 1; if ($newer) { exit 1 } else { exit 0 }"
    if errorlevel 1 set "NEED_COMPILE=1"
)

if "%NEED_COMPILE%"=="1" (
    echo [BUILD] Compiling Mirroring Monitor ^(release mode^)...
    cargo build --release --manifest-path "%SCRIPT_DIR%\Cargo.toml"
    if errorlevel 1 exit /b 1
    echo [BUILD] Binary ready at %BIN_PATH%
)

:: Non-interactive subcommand passthrough if arguments are passed
if not "%~1"=="" (
    "%BIN_PATH%" %*
    exit /b %errorlevel%
)

:MENU
echo.
echo =====================================================
echo    MIRRORING MONITOR - ACCOUNT ^& ACCESS CLI MANAGER
echo =====================================================
echo  Data Dir : %MIRRORING_DATA_DIR%
"%BIN_PATH%" check-init >nul 2>&1
if not errorlevel 1 (
    echo  Primary  : CONFIGURED ^(Ready^)
) else (
    echo  Primary  : NOT CONFIGURED ^(Setup Required^)
)
echo -----------------------------------------------------
echo   1^) Set / Reset Primary Root Admin ^(CLI Exclusive^)
echo   2^) List All Dashboard Accounts
echo   3^) Create Secondary Account ^(admin / viewer^)
echo   4^) Update Secondary Account ^(username / password / role^)
echo   5^) Delete Secondary Account
echo   0^) Exit
echo -----------------------------------------------------
set /p "CHOICE=Select option [0-5]: "

if "%CHOICE%"=="1" goto OPT_PRIMARY
if "%CHOICE%"=="2" goto OPT_LIST
if "%CHOICE%"=="3" goto OPT_CREATE
if "%CHOICE%"=="4" goto OPT_UPDATE
if "%CHOICE%"=="5" goto OPT_DELETE
if "%CHOICE%"=="0" (
    echo Bye.
    exit /b 0
)
echo Invalid option. Choose 0-5.
goto MENU

:OPT_PRIMARY
echo.
echo --- Configure Primary Root Admin ---
set /p "P_USER=Primary Admin Username (e.g. admin): "
call :READ_PASS "Primary Admin Password" P_PASS
"%BIN_PATH%" set-primary "!P_USER!" "!P_PASS!"
goto MENU

:OPT_LIST
echo.
"%BIN_PATH%" list-users
goto MENU

:OPT_CREATE
echo.
echo --- Create Secondary Account ---
set /p "S_USER=Username: "
call :READ_PASS "Password" S_PASS
set /p "S_ROLE=Role [admin/viewer] (default: admin): "
if "!S_ROLE!"=="" set "S_ROLE=admin"
"%BIN_PATH%" create-user "!S_USER!" "!S_PASS!" "!S_ROLE!"
goto MENU

:OPT_UPDATE
echo.
"%BIN_PATH%" list-users
echo.
set /p "T_ID=Target Username or ID to update: "
set /p "N_USER=New Username (leave empty to keep): "
set /p "CHG_PW=Change Password? [y/N]: "
set "N_PASS="
if /i "!CHG_PW!"=="y" call :READ_PASS "New Password" N_PASS
set /p "N_ROLE=New Role [admin/viewer] (leave empty to keep): "

if not "!N_USER!"=="" if not "!N_PASS!"=="" if not "!N_ROLE!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --username "!N_USER!" --password "!N_PASS!" --role "!N_ROLE!"
    goto MENU
)
if not "!N_USER!"=="" if not "!N_PASS!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --username "!N_USER!" --password "!N_PASS!"
    goto MENU
)
if not "!N_USER!"=="" if not "!N_ROLE!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --username "!N_USER!" --role "!N_ROLE!"
    goto MENU
)
if not "!N_PASS!"=="" if not "!N_ROLE!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --password "!N_PASS!" --role "!N_ROLE!"
    goto MENU
)
if not "!N_USER!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --username "!N_USER!"
    goto MENU
)
if not "!N_PASS!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --password "!N_PASS!"
    goto MENU
)
if not "!N_ROLE!"=="" (
    "%BIN_PATH%" update-user "!T_ID!" --role "!N_ROLE!"
    goto MENU
)
"%BIN_PATH%" update-user "!T_ID!"
goto MENU

:OPT_DELETE
echo.
"%BIN_PATH%" list-users
echo.
set /p "D_ID=Target Username or ID to delete: "
set /p "CONFIRM_DEL=Confirm delete '!D_ID!'? [y/N]: "
if /i "!CONFIRM_DEL!"=="y" (
    "%BIN_PATH%" delete-user "!D_ID!"
) else (
    echo Cancelled.
)
goto MENU

:READ_PASS
set "_PROMPT=%~1"
:READ_PASS_LOOP
for /f "usebackq delims=" %%P in (`powershell -NoProfile -Command "$p1 = Read-Host '%_PROMPT%' -AsSecureString; $p2 = Read-Host 'Confirm password' -AsSecureString; $b1 = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($p1)); $b2 = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($p2)); if ($b1.Length -lt 4) { Write-Output 'ERR_SHORT' } elseif ($b1 -ne $b2) { Write-Output 'ERR_MISMATCH' } else { Write-Output $b1 }"`) do set "_RES=%%P"
if "!_RES!"=="ERR_SHORT" (
    echo [WARN] Password must be at least 4 characters.
    goto READ_PASS_LOOP
)
if "!_RES!"=="ERR_MISMATCH" (
    echo [WARN] Passwords do not match. Try again.
    goto READ_PASS_LOOP
)
set "%~2=!_RES!"
exit /b 0
