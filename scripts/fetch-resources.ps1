#Requires -Version 5.1
<#
.SYNOPSIS
    Downloads the native runtime assets that Echo Notes bundles with the app:
      * silero_vad.onnx   (Silero VAD v6.3 speech probability model)
      * onnxruntime.dll   (ONNX Runtime 1.20.0 for Windows x64)

.DESCRIPTION
    Both files are binary assets and are intentionally not committed to git.
    Run this script before `pnpm tauri build` (the Windows GitHub Actions
    workflow does this automatically). Every download is pinned to a specific
    URL and verified against a SHA-256 checksum so a changed or truncated
    download fails the build instead of shipping broken VAD assets.

.EXAMPLE
    pwsh -File scripts/fetch-resources.ps1
#>
[CmdletBinding()]
param()

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

# Windows PowerShell 5.1 may default to older TLS versions; GitHub requires 1.2+.
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    # .NET Core / PowerShell 7 manages TLS automatically.
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$projectRoot = Split-Path -Parent $scriptDir
$resourcesDir = Join-Path (Join-Path $projectRoot "src-tauri") "resources"

New-Item -ItemType Directory -Force -Path $resourcesDir | Out-Null

$sileroVersion = "v6.3"
$sileroUrl = "https://github.com/snakers4/silero-vad/raw/$sileroVersion/src/silero_vad/data/silero_vad.onnx"
$sileroSha256 = "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31"

$ortVersion = "1.20.0"
$ortZipName = "onnxruntime-win-x64-$ortVersion.zip"
$ortUrl = "https://github.com/microsoft/onnxruntime/releases/download/v$ortVersion/$ortZipName"
$ortZipSha256 = "b372de85cedd9387a0d4386b982265e8420e5bcc2f29394317e76525b832942e"
$ortDllRelative = "onnxruntime-win-x64-$ortVersion/lib/onnxruntime.dll"
$ortDllSha256 = "52f8ebe8f08f369a44fed6d1cb680c7c89169795e1c2949ee25b88b538ef0948"

function Get-Sha256 {
    param([Parameter(Mandatory = $true)][string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Save-Download {
    param(
        [Parameter(Mandatory = $true)][string]$Uri,
        [Parameter(Mandatory = $true)][string]$Destination
    )
    if (Test-Path -LiteralPath $Destination) {
        Remove-Item -LiteralPath $Destination -Force
    }
    Write-Host "Downloading $Uri"
    Invoke-WebRequest -Uri $Uri -OutFile $Destination -UseBasicParsing
}

function Remove-PathIfExists {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (Test-Path -LiteralPath $Path) {
        Remove-Item -LiteralPath $Path -Recurse -Force
    }
}

# --- Silero VAD model -------------------------------------------------------
$modelPath = Join-Path $resourcesDir "silero_vad.onnx"
if ((Test-Path -LiteralPath $modelPath) -and ((Get-Sha256 $modelPath) -eq $sileroSha256)) {
    Write-Host "silero_vad.onnx is already present and verified."
} else {
    $tempModel = Join-Path ([IO.Path]::GetTempPath()) ("echonotes-silero-" + [Guid]::NewGuid().ToString("N") + ".onnx")
    try {
        Save-Download -Uri $sileroUrl -Destination $tempModel
        $actual = Get-Sha256 $tempModel
        if ($actual -ne $sileroSha256) {
            throw "silero_vad.onnx checksum mismatch: expected $sileroSha256 but got $actual."
        }
        Move-Item -LiteralPath $tempModel -Destination $modelPath -Force
    } finally {
        if (Test-Path -LiteralPath $tempModel) {
            Remove-Item -LiteralPath $tempModel -Force
        }
    }
    Write-Host "silero_vad.onnx downloaded and verified ($sileroSha256)."
}

# --- ONNX Runtime DLL -------------------------------------------------------
$dllPath = Join-Path $resourcesDir "onnxruntime.dll"
if ((Test-Path -LiteralPath $dllPath) -and ((Get-Sha256 $dllPath) -eq $ortDllSha256)) {
    Write-Host "onnxruntime.dll is already present and verified."
} else {
    $workDir = Join-Path ([IO.Path]::GetTempPath()) ("echonotes-ort-" + [Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $workDir | Out-Null
    try {
        $zipPath = Join-Path $workDir $ortZipName
        Save-Download -Uri $ortUrl -Destination $zipPath

        $actualZip = Get-Sha256 $zipPath
        if ($actualZip -ne $ortZipSha256) {
            throw "onnxruntime archive checksum mismatch: expected $ortZipSha256 but got $actualZip."
        }

        Write-Host "Extracting $ortZipName"
        Expand-Archive -LiteralPath $zipPath -DestinationPath $workDir -Force

        $relativeParts = $ortDllRelative -split "/"
        $extractedDll = $workDir
        foreach ($part in $relativeParts) {
            $extractedDll = Join-Path $extractedDll $part
        }
        if (-not (Test-Path -LiteralPath $extractedDll)) {
            throw "The ONNX Runtime archive did not contain $ortDllRelative."
        }

        $actualDll = Get-Sha256 $extractedDll
        if ($actualDll -ne $ortDllSha256) {
            throw "onnxruntime.dll checksum mismatch: expected $ortDllSha256 but got $actualDll."
        }

        Copy-Item -LiteralPath $extractedDll -Destination $dllPath -Force
        Write-Host "onnxruntime.dll extracted and verified ($ortDllSha256)."
    } finally {
        Remove-PathIfExists -Path $workDir
    }
}

Write-Host ""
Write-Host "Echo Notes native resources are ready in $resourcesDir"
Write-Host "  silero_vad.onnx  $(Get-Sha256 $modelPath)"
Write-Host "  onnxruntime.dll  $(Get-Sha256 $dllPath)"
