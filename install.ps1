<#
.SYNOPSIS
Builds Control Center and starts it as administrator at every logon, without a UAC prompt.
.PARAMETER Uninstall
Removes the program, its logon task and its shortcut. Settings are kept.
#>
param([switch]$Uninstall, [string]$User = "$env:USERDOMAIN\$env:USERNAME", [switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$name = 'Control Center (Rust)'
# Only administrators can write here. It matters: the logon task runs this file as administrator.
$directory = Join-Path $env:ProgramFiles 'control-center'
$program = Join-Path $directory 'control-center.exe'
$shortcut = Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\$name.lnk"

if (-not $Uninstall -and -not $SkipBuild) {
    cargo build --release --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'The build failed' }
}

$identity = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $identity.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $arguments = '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-SkipBuild', '-User', "`"$User`""
    if ($Uninstall) { $arguments += '-Uninstall' }
    $process = Start-Process (Get-Process -Id $PID).Path $arguments -Verb RunAs -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "Failed with exit code $($process.ExitCode)" }
    Write-Host $(if ($Uninstall) { 'Uninstalled.' } else { 'Installed and started: see the tray icon.' })
    return
}

# Ask the running copy to quit, so that it restores the screen colors.
$running = @(Get-Process control-center -ErrorAction Ignore | Where-Object Path -EQ $program)
if ($running) {
    & "$env:SystemRoot\System32\taskkill.exe" /IM control-center.exe | Out-Null
    $running | Wait-Process -Timeout 5 -ErrorAction Ignore
    $running | Where-Object { -not $_.HasExited } | Stop-Process -Force
}

if ($Uninstall) {
    Unregister-ScheduledTask $name -Confirm:$false -ErrorAction Ignore
    Remove-Item $shortcut, $program, $directory -ErrorAction Ignore
    return
}

New-Item -ItemType Directory -Force $directory | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'target\release\control-center.exe') $program -Force

$task = @{
    TaskName  = $name
    Action    = New-ScheduledTaskAction -Execute $program
    Trigger   = New-ScheduledTaskTrigger -AtLogOn -User $User
    Principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Highest
    # The defaults would not start it on battery, and would stop it after three days.
    Settings  = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 5
}
Register-ScheduledTask @task -Force | Out-Null

$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $program
$link.Save()

Start-ScheduledTask $name
