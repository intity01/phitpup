# Runs on the host. Builds PhitPup 0.4.13 and the demo driver, copies them with
# ffmpeg into stage\bin, and writes phitpup-preview.wsb for Windows Sandbox.
# Nothing here needs admin rights. Open the .wsb afterwards to start the stage.
$ErrorActionPreference = 'Stop'
$preview = Split-Path -Parent $PSScriptRoot          # promo\preview
$root = Resolve-Path (Join-Path $preview '..\..')     # the repo
$bin = Join-Path $PSScriptRoot 'bin'
$raw = Join-Path $preview 'raw'
New-Item -ItemType Directory -Force $bin, $raw, (Join-Path $raw 'jobs') | Out-Null

Push-Location $root
try {
    $tag = git describe --tags --exact-match 2>$null
    if ($tag -ne 'v0.4.13') { throw "HEAD is not v0.4.13 (got '$tag'); check out the release first" }
    cargo build --release -p phitpup -p xtask --quiet
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    $target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
} finally { Pop-Location }

Copy-Item (Join-Path $target 'release\phitpup.exe'), (Join-Path $target 'release\xtask.exe') $bin -Force
# The two builds need the Visual C++ runtime; a fresh Sandbox may not have it.
Copy-Item "$env:SystemRoot\System32\vcruntime140.dll", "$env:SystemRoot\System32\vcruntime140_1.dll" $bin -Force
$ffmpeg = (Get-Command ffmpeg).Source
Copy-Item $ffmpeg $bin -Force
# Windows Sandbox has no Notepad. xtask finds programs next to itself first.
Copy-Item "$env:SystemRoot\System32\notepad.exe" $bin -Force
New-Item -ItemType Directory -Force (Join-Path $bin 'en-US') | Out-Null
Copy-Item "$env:SystemRoot\System32\en-US\notepad.exe.mui" (Join-Path $bin 'en-US') -Force

$wsb = @"
<Configuration>
  <VGpu>Enable</VGpu>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <PrinterRedirection>Disable</PrinterRedirection>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <MemoryInMB>6144</MemoryInMB>
  <MappedFolders>
    <MappedFolder><HostFolder>$PSScriptRoot</HostFolder><SandboxFolder>C:\stage</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$(Join-Path $preview 'pages')</HostFolder><SandboxFolder>C:\pages</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$raw</HostFolder><SandboxFolder>C:\raw</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand><Command>powershell -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\stage\setup.ps1</Command></LogonCommand>
</Configuration>
"@
Set-Content -Encoding utf8 (Join-Path $PSScriptRoot 'phitpup-preview.wsb') $wsb
Get-FileHash (Join-Path $bin '*') -Algorithm SHA256 | ForEach-Object { '{0}  {1}' -f $_.Hash.ToLower(), (Split-Path -Leaf $_.Path) } |
    Set-Content -Encoding utf8 (Join-Path $raw 'stage-bin.sha256')
Write-Output "ready: open $(Join-Path $PSScriptRoot 'phitpup-preview.wsb')"
