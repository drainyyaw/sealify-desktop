param([switch]$Initialize)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$output = "$root\target\release"
$publicFile = "$PSScriptRoot\UpdateKey.pub"
$name = 'Sealify.Desktop.Release.v1'
$format = [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob
if ($Initialize) {
    if (Test-Path -LiteralPath $publicFile) { throw 'A public key is already pinned. Do not replace it for an existing channel.' }
    if (![Security.Cryptography.CngKey]::Exists($name)) {
        $options = New-Object Security.Cryptography.CngKeyCreationParameters
        $options.KeyUsage = [Security.Cryptography.CngKeyUsages]::Signing
        $options.ExportPolicy = [Security.Cryptography.CngExportPolicies]::AllowExport
        $created = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, $name, $options)
        $created.Dispose()
    }
}

$key = [Security.Cryptography.CngKey]::Open($name)
try {
    $public = [Convert]::ToBase64String($key.Export($format))
    if ($Initialize) {
        Set-Content -LiteralPath $publicFile -Value $public -Encoding Ascii -NoNewline
        Write-Output 'Pinned public key. The signing key stays in the current Windows user CNG store.'
        return
    }
    if ($public -cne (Get-Content -LiteralPath $publicFile -Raw).Trim()) { throw 'Wrong update signing key' }
    $version = (Get-Content "$root\App\package.json" -Raw | ConvertFrom-Json).version
    function Asset([string]$file) {
        $item = Get-Item -LiteralPath "$output\$file"
        if ($item.VersionInfo.ProductVersion -ne $version) { throw "Wrong version in $file" }
        @{size=$item.Length; sha256=(Get-FileHash -LiteralPath $item.FullName).Hash}
    }
    $manifest = @{
        version=$version
        lyrics=(Get-FileHash -LiteralPath "$root\target\setup\LyricsSync.zip").Hash
        player=(Asset 'SealifyUpdate.exe')
        setup=(Asset 'SealifySetup.exe')
    } | ConvertTo-Json -Compress
    $bytes = [Text.Encoding]::UTF8.GetBytes($manifest)
    $signer = [Security.Cryptography.ECDsaCng]::new($key)
    try {
        $signer.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
        $signature = $signer.SignData($bytes)
        if (!$signer.VerifyData($bytes, $signature)) { throw 'Update signature verification failed' }
        $update = [ordered]@{
            manifest = $manifest
            signature = [Convert]::ToBase64String($signature)
        } | ConvertTo-Json -Compress
        [IO.File]::WriteAllText("$output\Update.json", $update, [Text.UTF8Encoding]::new($false))
        if ($version -eq '0.13.1') {
            [IO.File]::WriteAllBytes("$output\latest.json", $bytes)
            [IO.File]::WriteAllBytes("$output\latest.json.sig", $signature)
        }
    } finally { $signer.Dispose() }
    Write-Output "Before tagging v${version}, copy target\release\Update.json to Installer\Update.json and commit it."
    Write-Output "Release v${version}: Sealify.exe, SealifySetup.exe, SealifyUpdate.exe"
    if ($version -eq '0.13.1') {
        Write-Output 'Also attach latest.json and latest.json.sig for clients running 0.13.0.'
    }
} finally { $key.Dispose() }
