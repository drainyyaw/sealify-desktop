param([string]$Source, [Parameter(Mandatory)][string]$Work)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$scripts = "$root\App\scripts\lyrics-sync"
if (!$Source) {
    $target = "$Work\lyrics"
    $Source = "$target\lyrics-sync-build\dist\LyricsSync"
    $tested = "$target\release\LyricsSync\LyricsSync.exe"
    $latest = Get-ChildItem -LiteralPath $scripts -File | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if (!(Test-Path -LiteralPath $tested) -or !(Test-Path -LiteralPath "$Source\LyricsSync.exe") -or
        (Get-Item -LiteralPath $tested).LastWriteTimeUtc -lt $latest.LastWriteTimeUtc -or
        (Get-FileHash -LiteralPath $tested).Hash -ne (Get-FileHash -LiteralPath "$Source\LyricsSync.exe").Hash) {
        $python = "$root\.tools\lyrics-sync-dml-venv\Scripts\python.exe"
        if (!(Test-Path -LiteralPath $python)) {
            python.exe -m venv "$root\.tools\lyrics-sync-dml-venv" | Out-Host
            if ($LASTEXITCODE) { throw 'Creating the LyricsSync build environment requires Python 3.14 x64' }
            & $python -m pip install -r "$scripts\requirements.txt" | Out-Host
            if ($LASTEXITCODE) { throw 'LyricsSync dependencies failed' }
        }
        & $python "$scripts\build.py" $target | Out-Host
        if ($LASTEXITCODE) { throw 'LyricsSync build or verification failed' }
    }
}
$Source = (Get-Item -LiteralPath $Source).FullName.TrimEnd('\')
$required = @('LyricsSync.exe','silero.onnx','model.int8.onnx','vocals.fp16.onnx','accompaniment.fp16.onnx',
    'UVR-MDX-NET-Voc_FT.onnx','UVR-MDX-NET-Inst_HQ_4.onnx','Licenses\MDX.txt','_internal\onnxruntime\capi\DirectML.dll',
    '_internal\base_library.zip','_internal\python314.dll','_internal\onnxruntime\capi\onnxruntime.dll',
    'Licenses\Silero.txt','Licenses\GigaAM.txt','Licenses\Spleeter.txt','Licenses\Python.txt')
foreach ($relative in $required) {
    if (!(Test-Path -LiteralPath "$Source\$relative" -PathType Leaf) -or (Get-Item -LiteralPath "$Source\$relative").Length -eq 0) {
        throw "Incomplete LyricsSync bundle: $relative"
    }
}
$entries = @(Get-ChildItem -LiteralPath $Source -Force -Recurse)
$files = @($entries | Where-Object { !$_.PSIsContainer })
foreach ($entry in $entries) {
    $relative = $entry.FullName.Substring($Source.Length+1)
    if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $relative -notmatch '^[a-zA-Z0-9_.\\-]+$' -or
        ($relative.Split('\')[0] -notin @('_internal','Licenses','LyricsSync.exe','silero.onnx','model.int8.onnx','vocals.fp16.onnx','accompaniment.fp16.onnx','UVR-MDX-NET-Voc_FT.onnx','UVR-MDX-NET-Inst_HQ_4.onnx'))) {
        throw "Unexpected entry in LyricsSync: $relative"
    }
}

# Generate literal file names for uninstall. Do not traverse directory links or
# remove other files a listener may have added alongside the packaged module.
function CleanupLines([string]$directory) {
    $relative = $directory.Substring($Source.Length)
    $dest = '$INSTDIR\LyricsSync' + $relative
    'System::Call ''kernel32::GetFileAttributesW(w "' + $dest + '")i.r7'''
    'IntOp $7 $7 & 0x410'
    '${If} $7 = 0x10'
    foreach ($entry in Get-ChildItem -LiteralPath $directory -Force) {
        if ($entry.PSIsContainer) { CleanupLines $entry.FullName }
        else { 'Delete "' + $dest + '\' + $entry.Name + '"' }
    }
    if (!$relative) { 'Delete "$INSTDIR\LyricsSync\.sealify-lyrics-v1"' }
    'RMDir "' + $dest + '"'
    '${EndIf}'
}
CleanupLines $Source | Set-Content -LiteralPath "$Work\LyricsCleanup.nsh" -Encoding ASCII
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = "$Work\LyricsSync.zip"
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip }
[IO.Compression.ZipFile]::CreateFromDirectory($Source, $zip, [IO.Compression.CompressionLevel]::Optimal, $false)
$kb = [Math]::Ceiling(($files | Measure-Object Length -Sum).Sum / 1KB)
$longest = ($files.FullName | ForEach-Object { $_.Length - $Source.Length } | Measure-Object -Maximum).Maximum
Write-Host "LyricsSync: $($files.Count) files, $kb KiB"
[PSCustomObject]@{ Path=$Source; KB=$kb; Longest=$longest; Hash=(Get-FileHash -LiteralPath $zip).Hash }
