<#
.SYNOPSIS
    Downloads and installs the free, offline Piper neural TTS engine and a studio-grade
    neural voice model into %APPDATA%\Clair\voices\ (zero LLM tokens, 100% offline).

.EXAMPLE
    .\scripts\install-voice.ps1            # Installs French (fr_FR-siwis-medium)
    .\scripts\install-voice.ps1 -Lang es   # Installs Spanish (es_ES-davefx-medium)
#>
param(
    [ValidateSet("fr", "ar", "en", "es", "de", "it")]
    [string]$Lang = "fr"
)

$ErrorActionPreference = "Stop"
$VoicesDir = Join-Path $env:APPDATA "Clair\voices"
New-Item -ItemType Directory -Force $VoicesDir | Out-Null

$PiperExe = Join-Path $VoicesDir "piper\piper.exe"
if (-not (Test-Path $PiperExe)) {
    $zipUrl = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip"
    $zipPath = Join-Path $env:TEMP "clair-piper-windows-amd64.zip"
    Write-Host "Downloading Piper neural TTS engine (~22 MB)..." -ForegroundColor Cyan
    Invoke-WebRequest -Uri $zipUrl -OutFile $zipPath -UseBasicParsing
    Expand-Archive -Path $zipPath -DestinationPath $VoicesDir -Force
    Remove-Item $zipPath -Force -ErrorAction SilentlyContinue
    Write-Host "Installed Piper engine at $PiperExe" -ForegroundColor Green
} else {
    Write-Host "Piper engine already installed at $PiperExe" -ForegroundColor DarkGray
}

$VoiceMap = @{
    "fr" = @{
        Name = "fr_FR-siwis-medium"
        Path = "fr/fr_FR/siwis/medium/fr_FR-siwis-medium"
    }
    "ar" = @{
        Name = "ar_JO-kareem-medium"
        Path = "ar/ar_JO/kareem/medium/ar_JO-kareem-medium"
    }
    "en" = @{
        Name = "en_US-amy-medium"
        Path = "en/en_US/amy/medium/en_US-amy-medium"
    }
    "es" = @{
        Name = "es_ES-davefx-medium"
        Path = "es/es_ES/davefx/medium/es_ES-davefx-medium"
    }
    "de" = @{
        Name = "de_DE-thorsten-medium"
        Path = "de/de_DE/thorsten/medium/de_DE-thorsten-medium"
    }
    "it" = @{
        Name = "it_IT-paola-medium"
        Path = "it/it_IT/paola/medium/it_IT-paola-medium"
    }
}

$voice = $VoiceMap[$Lang]
$baseUrl = "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/$($voice.Path)"
$onnxDest = Join-Path $VoicesDir "$($voice.Name).onnx"
$jsonDest = Join-Path $VoicesDir "$($voice.Name).onnx.json"

if (-not (Test-Path $onnxDest)) {
    Write-Host "Downloading neural voice $($voice.Name).onnx (~63 MB)..." -ForegroundColor Cyan
    Invoke-WebRequest -Uri "$baseUrl.onnx" -OutFile $onnxDest -UseBasicParsing
}
if (-not (Test-Path $jsonDest)) {
    Invoke-WebRequest -Uri "$baseUrl.onnx.json" -OutFile $jsonDest -UseBasicParsing
}

Write-Host "Ready! Neural voice '$($voice.Name)' installed in $VoicesDir" -ForegroundColor Green
