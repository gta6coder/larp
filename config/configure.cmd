@echo off
setlocal
set /p "GAME=Enter full game directory: "
set "GAME=%GAME:"=%"
if not exist "%GAME%\game_scarlett_master.exe" (
    echo Invalid game directory.
    pause
    exit /b 1
)
> "%~dp0game-dir.txt" echo %GAME%
echo Game directory saved.
pause
