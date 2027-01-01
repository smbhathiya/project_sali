@echo off
rem  release 0.5.0   GitHub tests, builds and publishes this version
rem  release test    GitHub only tests and builds it
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0release.ps1" %*
exit /b %errorlevel%
