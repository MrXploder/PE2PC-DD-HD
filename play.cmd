@echo off
setlocal
set "ROOT=%~dp0"
set "PE2_HOME=%ROOT%data"
set "PE2_MODS=1"
if not defined PE2_MODEL_LIGHT set "PE2_MODEL_LIGHT=pixel"
if not defined PE2_MODEL_DEPTH set "PE2_MODEL_DEPTH=1"
if not defined PE2_MODEL_DUMP set "PE2_MODEL_DUMP=1"
if not defined PE2_TRACE set "PE2_TRACE=models"
set "DISK1=%ROOT%disk\1.chd"
set "DISK2=%ROOT%disk\2.chd"
if not exist "%DISK1%" (
    echo No se encontro el Disco 1 en disk.
    exit /b 1
)
if not exist "%DISK2%" (
    echo No se encontro el Disco 2 en disk.
    exit /b 1
)
cd /d "%ROOT%"
"%ROOT%pe2.exe" "%DISK1%" "%DISK2%" >> "%ROOT%game.log" 2>&1
exit /b %ERRORLEVEL%
