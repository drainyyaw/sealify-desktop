param([string]$Player, [switch]$TestBuild, [string]$LyricsSyncDir)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$root = (Get-Location).Path
$work = "$root\target\setup"
$cache = "$root\.tools"
$nsis = "$cache\SealifyInstaller\nsis-3.13\makensis.exe"
$webview = "$cache\MicrosoftEdgeWebview2Setup.exe"
$msbuild = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\MSBuild.exe"
$key = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\app.sealify.desktop'
$output = "$root\target\release"
$configuration = 'Release'
New-Item -ItemType Directory -Force -Path $work,$cache | Out-Null

if (!(Test-Path 'App\node_modules\playwright-core\package.json')) {
    npm.cmd --prefix App ci
    if ($LASTEXITCODE) { throw 'npm ci failed' }
}
node.exe App\scripts\setup-art.mjs
if ($LASTEXITCODE) { throw 'Artwork export failed' }

if (!$Player) {
    $env:CARGO_TARGET_DIR = "$work\player"
    npm.cmd --prefix App run release
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $Player = "$work\player\release\Sealify.exe"
}
$exe = Get-Item -LiteralPath $Player
$version = (Get-Content App\package.json -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$' -or $exe.VersionInfo.ProductVersion -ne $version) {
    throw "Expected Sealify $version, found $($exe.VersionInfo.ProductVersion) in $Player"
}

function Download($url, $file) {
    curl.exe -fLsS --proto '=https' --proto-redir '=https' --retry 2 --max-time 150 -o $file $url
    if ($LASTEXITCODE) { throw "Download failed: $url" }
}

if (!(Test-Path -LiteralPath $nsis)) {
    $zip = "$cache\sealify-nsis-3.13.zip"
    Download 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip' $zip
    if ((Get-FileHash -LiteralPath $zip).Hash -ne 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8') {
        throw 'NSIS archive hash mismatch'
    }
    Expand-Archive -LiteralPath $zip -DestinationPath "$cache\SealifyInstaller" -Force
}
if (!(Test-Path -LiteralPath $webview)) {
    Download 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' $webview
}
$signature = Get-AuthenticodeSignature -LiteralPath $webview
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
    throw 'Could not verify the Microsoft WebView2 bootstrapper signature'
}

$lyrics = & "$PSScriptRoot\LyricsPackage.ps1" -Source $LyricsSyncDir -Work $work
$flags = @()
if ($TestBuild) {
    $key = 'Software\SealifySetupTest\' + [guid]::NewGuid().ToString('N')
    $output = "$work\test"
    $configuration = 'Test'
    $flags += '/DTEST_BUILD'
}
$kb = [Math]::Ceiling($exe.Length / 1KB)
& $nsis /V2 /INPUTCHARSET UTF8 /WX "/DPLAYER=$($exe.FullName)" "/DVERSION=$version" "/DKEY=$key" `
    "/DSIZE_KB=$kb" "/DLYRICS_KB=$($lyrics.KB)" "/DLYRICS_HASH=$($lyrics.Hash)" "/DLYRICS_CLEANUP=$work\LyricsCleanup.nsh" "/DOUTPUT=$work\Package.exe" @flags Installer\Package.nsi
if ($LASTEXITCODE) { throw 'NSIS failed' }
@"
using System.Reflection;
[assembly: AssemblyTitle("Sealify Setup")]
[assembly: AssemblyProduct("Sealify")]
[assembly: AssemblyVersion("$version.0")]
[assembly: AssemblyInformationalVersion("$version")]
namespace Sealify {
    internal static partial class Package {
        internal const string UninstallKey = @"HKEY_CURRENT_USER\$key";
        internal const string Version = "$version";
        internal const double SizeMB = $kb / 1024.0;
        internal const double LyricsMB = $($lyrics.KB) / 1024.0;
        internal const int LyricsPathLength = $($lyrics.Longest);
        internal const string LyricsHash = "$($lyrics.Hash)";
        internal const string PlayerHash = "$((Get-FileHash -LiteralPath $exe.FullName).Hash)";
    }
}
"@ | Set-Content -LiteralPath "$work\Version.cs" -Encoding UTF8
& $msbuild Installer\Setup.csproj /nologo /v:minimal /t:Rebuild "/p:Configuration=$configuration" "/p:OutputPath=$output" /p:UpdateOnly=true
if ($LASTEXITCODE) { throw 'Update package build failed' }
& $msbuild Installer\Setup.csproj /nologo /v:minimal /t:Rebuild "/p:Configuration=$configuration" "/p:OutputPath=$output"
if ($LASTEXITCODE) { throw 'Setup UI build failed' }
if ($TestBuild) {
    powershell.exe -NoProfile -STA -ExecutionPolicy RemoteSigned -File Installer\Preview.ps1 -Test -Player $exe.FullName -LyricsSyncDir $lyrics.Path
} else {
    powershell.exe -NoProfile -STA -ExecutionPolicy RemoteSigned -File Installer\Preview.ps1
}
if ($LASTEXITCODE) { throw 'Setup preview or tests failed' }
if (!$TestBuild) {
    if ([Security.Cryptography.CngKey]::Exists('Sealify.Desktop.Release.v1')) {
        & "$PSScriptRoot\Release.ps1"
    } else {
        Write-Warning 'Unsigned local build. Use Installer\Release.ps1 on the signing machine before publishing.'
    }
}
