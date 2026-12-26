@echo off
setlocal
set "app=%LOCALAPPDATA%\Programs\Moonlit"
set "build=%~dp0..\target\release\moonlit.exe"
if not exist "%app%\moonlit.exe" goto missing
if not exist "%build%" goto missing
copy /b /y "%app%\moonlit.exe" "%app%\moonlit.exe.bak" >nul || goto failed
copy /b /y "%build%" "%app%\moonlit.exe" >nul || goto failed
fc /b "%build%" "%app%\moonlit.exe" >nul || goto failed
echo Moonlit updated. You can launch it from the taskbar.
exit /b 0
:missing
echo Moonlit installation or release build not found.
pause
exit /b 1
:failed
echo Update failed. Close Moonlit including its tray icon and try again.
pause
exit /b 1
