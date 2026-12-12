@echo off
title OpenCode Limit Bypass - Auto Install | https://github.com/hmk8386/OpenCode-Limit-Bypass
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
exit /b %ERRORLEVEL%