@echo off
rem Builds build\snipt.exe. Needs only the free Visual Studio Build Tools with "Desktop development with C++".
rem   build.cmd         the app
rem   build.cmd test    the tests, and runs them (safe to run at the same time as the app build)
setlocal
cd /d "%~dp0"
if defined VCINSTALLDIR goto ready
set "VCVARS="
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if exist "%VSWHERE%" for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VCVARS=%%i\VC\Auxiliary\Build\vcvars64.bat"
if not defined VCVARS for %%v in (18 2022 2019) do for %%e in (Enterprise Professional Community BuildTools) do for %%p in ("%ProgramFiles%" "%ProgramFiles(x86)%") do if not defined VCVARS if exist "%%~p\Microsoft Visual Studio\%%v\%%e\VC\Auxiliary\Build\vcvars64.bat" set "VCVARS=%%~p\Microsoft Visual Studio\%%v\%%e\VC\Auxiliary\Build\vcvars64.bat"
if not defined VCVARS (
  echo Could not find the C++ compiler. Install "Build Tools for Visual Studio" with "Desktop development with C++".
  exit /b 1
)
call "%VCVARS%" >nul 2>nul
:ready
if not exist build\obj mkdir build\obj

set "FLAGS=/nologo /std:c++20 /utf-8 /EHsc /MT /O1 /Gy /Gw /GS /guard:cf /W4 /wd4100 /wd4127 /MP /DNDEBUG"
rem Video and network libraries load only in the short processes that use them, so they cost the tray app nothing.
set "LIBS=user32.lib gdi32.lib shell32.lib shlwapi.lib ole32.lib oleaut32.lib advapi32.lib dwmapi.lib shcore.lib imm32.lib d2d1.lib dwrite.lib windowscodecs.lib windowsapp.lib d3d11.lib dxgi.lib mfplat.lib mfreadwrite.lib mfuuid.lib winhttp.lib bcrypt.lib version.lib delayimp.lib"
set "LINK_FLAGS=/nologo /OPT:REF /OPT:ICF /guard:cf /MANIFEST:NO /DYNAMICBASE /HIGHENTROPYVA /DELAYLOAD:d3d11.dll /DELAYLOAD:dxgi.dll /DELAYLOAD:mfplat.dll /DELAYLOAD:mfreadwrite.dll /DELAYLOAD:winhttp.dll /DELAYLOAD:bcrypt.dll /DELAYLOAD:version.dll"

if /i "%~1"=="test" goto test

rc /nologo /fo build\obj\snipt.res res\snipt.rc || exit /b 1
rem A running Snipt keeps its file locked, but Windows lets it be renamed out of the way.
if exist build\snipt-old.exe del /q build\snipt-old.exe >nul 2>nul
if exist build\snipt.exe move /y build\snipt.exe build\snipt-old.exe >nul 2>nul
cl %FLAGS% /GL /c /Fobuild\obj\ src\*.cpp || exit /b 1
link %LINK_FLAGS% /LTCG /SUBSYSTEM:WINDOWS /OUT:build\snipt.exe build\obj\*.obj build\obj\snipt.res %LIBS% || exit /b 1
if exist build\snipt-old.exe del /q build\snipt-old.exe >nul 2>nul
for %%f in (build\snipt.exe) do echo Built %%f, %%~zf bytes
exit /b 0

:test
if not exist build\testobj mkdir build\testobj
rc /nologo /fo build\testobj\snipt.res res\snipt.rc || exit /b 1
cl %FLAGS% /DSNIPT_TESTS /c /Fobuild\testobj\ src\*.cpp tests\*.cpp || exit /b 1
link %LINK_FLAGS% /SUBSYSTEM:CONSOLE /OUT:build\snipt-tests.exe build\testobj\*.obj build\testobj\snipt.res %LIBS% || exit /b 1
build\snipt-tests.exe build\shots || exit /b 1
build\snipt-tests.exe capture || exit /b 1
build\snipt-tests.exe clipboard
exit /b %errorlevel%
