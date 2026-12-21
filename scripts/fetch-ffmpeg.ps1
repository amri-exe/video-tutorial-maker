<#
  Mengunduh FFmpeg untuk Windows 64-bit dan menaruhnya sebagai sidecar Tauri:
    src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe

  Versi, alamat unduh, dan SHA-256 dikunci di scripts/ffmpeg.lock.json.
  Berkas .exe tidak masuk repo (lihat .gitignore).

  Pakai:  npm run ffmpeg:unduh
  -Paksa      unduh ulang walau berkas sudah ada
  -CatatHash  hanya untuk pemelihara saat mengganti versi: menulis SHA-256
              hasil unduhan ke ffmpeg.lock.json. Cocokkan dulu dengan nilai
              yang diterbitkan pembuat build sebelum di-commit.
#>
param(
  [switch]$Paksa,
  [switch]$CatatHash
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$root = Split-Path -Parent $PSScriptRoot
$lockPath = Join-Path $PSScriptRoot 'ffmpeg.lock.json'
$lock = Get-Content -Raw $lockPath | ConvertFrom-Json
$targetDir = Join-Path $root 'src-tauri\binaries'
$target = Join-Path $targetDir 'ffmpeg-x86_64-pc-windows-msvc.exe'
$stamp = Join-Path $targetDir 'ffmpeg.version'

if (-not $Paksa -and -not $CatatHash -and (Test-Path $target) -and (Test-Path $stamp) -and
    ((Get-Content -Raw $stamp).Trim() -eq $lock.version)) {
  Write-Host "FFmpeg $($lock.version) sudah ada: $target"
  exit 0
}

if (-not $lock.sha256 -and -not $CatatHash) {
  throw 'SHA-256 belum diisi di scripts/ffmpeg.lock.json. Unduhan dibatalkan.'
}

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("ffmpeg-unduh-" + [System.Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
try {
  $zip = Join-Path $work 'ffmpeg.zip'
  Write-Host "Mengunduh FFmpeg $($lock.version)..."
  Invoke-WebRequest -Uri $lock.url -OutFile $zip -UseBasicParsing

  $hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
  if ($CatatHash) {
    $lock.sha256 = $hash
    ($lock | ConvertTo-Json) + "`n" | Set-Content -NoNewline -Encoding utf8 $lockPath
    Write-Host "SHA-256 dicatat: $hash"
  } elseif ($hash -ne $lock.sha256.ToLowerInvariant()) {
    throw "SHA-256 tidak cocok. Harapan: $($lock.sha256). Hasil: $hash"
  }

  Expand-Archive -Path $zip -DestinationPath $work
  $exe = Get-ChildItem -Path $work -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1
  if (-not $exe) { throw 'ffmpeg.exe tidak ditemukan di dalam arsip.' }

  New-Item -ItemType Directory -Force -Path $targetDir | Out-Null
  Copy-Item -Force $exe.FullName $target
  Set-Content -NoNewline -Encoding ascii $stamp $lock.version
  Write-Host "Selesai: $target"
} finally {
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
