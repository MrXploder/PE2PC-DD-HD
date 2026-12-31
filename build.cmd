@echo off
cd /d "%~dp0src"
python tools\build.py %*
exit /b %ERRORLEVEL%
