param([Parameter(Mandatory)][string]$PreviousPlayer)

$ErrorActionPreference = 'Stop'
$work = Join-Path (Split-Path $PSScriptRoot) 'target\setup\test'
$old = Get-Item -LiteralPath $PreviousPlayer
$previous = $old.VersionInfo.ProductVersion
$small = "$work\SealifyUpdate.exe"
$full = "$work\SealifySetup.exe"
function PackageField([string]$file, [string]$name) {
    $assembly = [Reflection.Assembly]::LoadFile($file)
    $assembly.GetType('Sealify.Package').GetField($name, 'NonPublic,Static').GetRawConstantValue()
}
$key = PackageField $small 'UninstallKey'
if ($key -notmatch '^HKEY_CURRENT_USER\\Software\\SealifySetupTest\\[0-9a-f]{32}$' -or
    (PackageField $full 'UninstallKey') -ne $key) { throw 'Expected matching test packages' }
$subkey = $key.Substring('HKEY_CURRENT_USER\'.Length)
if ([Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($subkey)) { throw 'Test registry key is in use' }
$version = PackageField $small 'Version'
$hash = PackageField $small 'PlayerHash'
$lyricsHash = PackageField $full 'LyricsHash'
if ([Version]$previous -ge [Version]$version) { throw 'Expected an earlier Sealify.exe' }
$sandbox = "$work\$([guid]::NewGuid().ToString('N'))"
$dir = "$sandbox\$([char]0x41c)$([char]0x443) 12\Sealify"
$target = "$dir\Sealify.exe"
function RunUpdate([string]$package, [string]$path, [string]$from, [int]$expected) {
    $options = '--update 2147483647 "' + $path + '" ' + $from + ' close'
    $lock = [IO.File]::OpenRead($package)
    try { $result = Start-Process -FilePath $package -ArgumentList $options -PassThru -Wait }
    finally { $lock.Dispose() }
    if ($result.ExitCode -ne $expected) { throw "Update exit code $($result.ExitCode), expected $expected" }
}

New-Item -ItemType Directory -Path "$dir\SealifyData" -Force | Out-Null
try {
    Set-Content -LiteralPath "$dir\SealifyData\keep.txt" -Value 'Saved library'
    $portable = "$sandbox\Portable player.exe"
    Copy-Item -LiteralPath $old.FullName -Destination $portable
    RunUpdate $small $portable $previous 0
    if ((Get-FileHash -LiteralPath $portable).Hash -ne $hash -or [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($subkey)) {
        throw 'Portable update failed or registered a new installation'
    }
    RunUpdate $small $portable $version 2
    RunUpdate $small $portable $previous 3

    Copy-Item -LiteralPath $old.FullName -Destination $target
    [Microsoft.Win32.Registry]::SetValue($key, 'InstallLocation', $dir)
    [Microsoft.Win32.Registry]::SetValue($key, 'DisplayVersion', $previous)
    [Microsoft.Win32.Registry]::SetValue($key, 'LoadBuiltinPlaylists', 0)
    [Microsoft.Win32.Registry]::SetValue($key, 'LyricsSync', 0)
    $locked = [IO.File]::OpenRead($target)
    try { RunUpdate $small $target $previous 5 } finally { $locked.Dispose() }
    if ((Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $old.FullName).Hash) { throw 'Locked player changed' }
    RunUpdate $small $target $previous 0
    if ((Get-FileHash -LiteralPath $target).Hash -ne $hash -or [Microsoft.Win32.Registry]::GetValue($key, 'DisplayVersion', '') -ne $version -or
        (Test-Path "$dir\LyricsSync")) { throw 'Player-only update failed' }

    Copy-Item -LiteralPath $old.FullName -Destination $target -Force
    [Microsoft.Win32.Registry]::SetValue($key, 'LyricsSync', 1)
    [Microsoft.Win32.Registry]::SetValue($key, 'DisplayVersion', $previous)
    New-Item -ItemType Directory -Path "$dir\LyricsSync" | Out-Null
    New-Item -ItemType File -Path "$dir\LyricsSync\.sealify-lyrics-v1" | Out-Null
    Set-Content -LiteralPath "$dir\LyricsSync\keep.txt" -Value 'Custom'
    RunUpdate $small $target $previous 5
    RunUpdate $full $target $previous 5
    if ((Get-Item -LiteralPath $target).VersionInfo.ProductVersion -ne $previous -or (Test-Path "$dir\LyricsSync\LyricsSync.exe")) {
        throw 'Player or models failed to roll back'
    }
    New-Item -ItemType File -Path "$dir\Uninstall.exe" | Out-Null
    RunUpdate $full $target $previous 0
    if ((Get-FileHash -LiteralPath $target).Hash -ne $hash -or !(Test-Path "$dir\LyricsSync\LyricsSync.exe") -or
        [Microsoft.Win32.Registry]::GetValue($key, 'LyricsHash', '') -ne $lyricsHash) { throw 'Model update failed' }
    Copy-Item -LiteralPath $old.FullName -Destination $target -Force
    $model = [IO.File]::OpenRead("$dir\LyricsSync\LyricsSync.exe")
    try { RunUpdate $small $target $previous 0 } finally { $model.Dispose() }
    if ((Get-Content -LiteralPath "$dir\SealifyData\keep.txt") -ne 'Saved library' -or
        (Get-Content -LiteralPath "$dir\LyricsSync\keep.txt") -ne 'Custom' -or
        [Microsoft.Win32.Registry]::GetValue($key, 'LoadBuiltinPlaylists', -1) -ne 0) { throw 'User data changed' }
    Write-Output "Passed $previous to ${version}: portable, installed, locked, rollback, model refresh, unchanged models, user data."
} finally {
    [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey($subkey, $false)
    Remove-Item -LiteralPath $sandbox -Recurse -Force
}
