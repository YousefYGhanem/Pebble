# Packs Pebble Native for the Microsoft Store, after `cargo build --release`:
#   powershell -ExecutionPolicy Bypass -File native-rs\installer\build-msix.ps1 -Target native-rs\target
# The package is not signed: the Store signs it. -Name and -Publisher come from Partner Center, Product identity.
param(
  [string]$Target = "$PSScriptRoot\..\target",
  [string]$Name = 'YousefGhanem.PebbleNative',
  [string]$Publisher = 'CN=75D4754E-F120-440E-A79A-0581F3A0BAAE'
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$Target = (Resolve-Path $Target).Path
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
$kit = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
if (-not $kit) { throw 'The Windows SDK (makeappx.exe) is not installed' }

$dir = "$Target\msix"
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory "$dir\Assets", "$dir\extension" | Out-Null
Copy-Item "$Target\release\PebbleNative.exe", "$Target\release\pebble.exe" $dir
Copy-Item "$root\..\extensions\chat\*" "$dir\extension"
$xml = (Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw -Encoding utf8).Replace('{name}', $Name).Replace('{publisher}', $Publisher).Replace('{version}', $version)
[IO.File]::WriteAllText("$dir\AppxManifest.xml", $xml)

# logos from the app's own icon (its largest picture); `part` is how much of the square it fills
Add-Type -AssemblyName System.Drawing
$bytes = [IO.File]::ReadAllBytes("$root\crates\pebble-app\res\copper.ico")
$best = 0..([BitConverter]::ToUInt16($bytes, 4) - 1) | ForEach-Object { $o = 6 + 16 * $_; $w = [int]$bytes[$o]; if ($w -eq 0) { $w = 256 }
  [pscustomobject]@{ w = $w; len = [BitConverter]::ToInt32($bytes, $o + 8); at = [BitConverter]::ToInt32($bytes, $o + 12) } } | Sort-Object w | Select-Object -Last 1
$art = [Drawing.Image]::FromStream((New-Object IO.MemoryStream(, [byte[]]$bytes[$best.at..($best.at + $best.len - 1)])))
function Save-Logo([string]$file, [int]$size, [double]$part = 1) {
  $b = New-Object Drawing.Bitmap $size, $size
  $g = [Drawing.Graphics]::FromImage($b)
  $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
  $s = $size * $part; $at = ($size - $s) / 2
  $g.DrawImage($art, [single]$at, [single]$at, [single]$s, [single]$s)
  $g.Dispose(); $b.Save("$dir\Assets\$file.png", [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
}
foreach ($scale in 100, 125, 150, 200, 400) {
  Save-Logo "StoreLogo.scale-$scale" ([int](50 * $scale / 100))
  Save-Logo "Square44x44Logo.scale-$scale" ([int](44 * $scale / 100))
  Save-Logo "Square150x150Logo.scale-$scale" ([int](150 * $scale / 100)) 0.6
}
# without a plate behind them: the taskbar, Start and notifications
foreach ($s in 16, 24, 32, 48, 256) { foreach ($form in '', '_altform-unplated', '_altform-lightunplated') { Save-Logo "Square44x44Logo.targetsize-$s$form" $s } }

Push-Location $dir
try {
  & "$kit\makepri.exe" createconfig /cf "$Target\priconfig.xml" /dq en-US /o | Out-Null
  # one package holds every logo size: no separate resource packs
  $pri = [xml](Get-Content "$Target\priconfig.xml" -Raw); $p = $pri.resources.SelectSingleNode('packaging'); if ($p) { [void]$pri.resources.RemoveChild($p) }; $pri.Save("$Target\priconfig.xml")
  & "$kit\makepri.exe" new /pr $dir /cf "$Target\priconfig.xml" /mn "$dir\AppxManifest.xml" /of "$dir\resources.pri" /o | Out-Null
  if ($LASTEXITCODE) { throw "makepri: $LASTEXITCODE" }
} finally { Pop-Location }
$out = "$Target\PebbleNative-$version-store.msix"
& "$kit\makeappx.exe" pack /d $dir /p $out /o | Select-Object -Last 3
if ($LASTEXITCODE) { throw "makeappx: $LASTEXITCODE" }
"$out ($([math]::Round((Get-Item $out).Length / 1MB, 1)) MB)"
