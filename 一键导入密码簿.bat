@echo off
chcp 65001 >nul
cd /d "%~dp0"
"C:\Users\DouJiao\.workbuddy\binaries\python\versions\3.13.12\pythonw.exe" "一键导入密码簿.pyw"
if errorlevel 1 (
  echo.
  echo 启动失败，尝试用窗口模式运行以查看错误：
  "C:\Users\DouJiao\.workbuddy\binaries\python\versions\3.13.12\python.exe" "一键导入密码簿.pyw"
  pause
)
