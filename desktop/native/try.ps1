# Plays two tones from two programs and records one, all but one, and everything. A build machine may have no sound device;
# then this only says so.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'target/release/rwnd-sound.exe'
$dir = Join-Path $env:TEMP 'rwnd-try'; New-Item -ItemType Directory -Force $dir | Out-Null

node -e @'
const fs = require('fs'); const [dir] = process.argv.slice(1);
for (const hz of [440, 880]) { const n = 48000 * 20, b = Buffer.alloc(44 + n * 2); b.write('RIFF'); b.writeUInt32LE(36 + n * 2, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(48000, 24); b.writeUInt32LE(96000, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) b.writeInt16LE(Math.round(6000 * Math.sin(2 * Math.PI * hz * i / 48000)), 44 + i * 2); fs.writeFileSync(dir + '/' + hz + '.wav', b); }
'@ $dir

Get-Service Audiosrv, AudioEndpointBuilder | Format-Table Name, Status
try { Start-Service AudioEndpointBuilder; Start-Service Audiosrv } catch { Write-Host "audio service: $_" }
Get-CimInstance Win32_SoundDevice | Format-Table Name, Status

$play = "`$p = New-Object System.Media.SoundPlayer('{0}'); `$p.Load(); `$p.PlaySync()"
$a = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', ($play -f "$dir/440.wav")
$b = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', ($play -f "$dir/880.wav")
Start-Sleep 3
Write-Host '--- who plays'; & $exe list 2>&1 | Out-Host

foreach ($case in @(@('only', $a.Id, 'only the 440 Hz one'), @('without', $a.Id, 'all but the 440 Hz one'), @('without', $PID, 'everything'))) {
  $out = "$dir/out.raw"; $err = "$dir/err.txt"
  $r = Start-Process $exe -PassThru -NoNewWindow -ArgumentList $case[0], $case[1] -RedirectStandardOutput $out -RedirectStandardError $err
  Start-Sleep 3; if (-not $r.HasExited) { Stop-Process $r }
  Start-Sleep 1
  Write-Host "--- $($case[2]): $(Get-Content $err -ErrorAction SilentlyContinue)"
  node -e @'
const b = require('fs').readFileSync(process.argv[1]); const n = Math.floor(b.length / 8);
const at = (hz) => { let s = 0, c = 0; for (let i = 0; i < n; i++) { const v = b.readFloatLE(i * 8), w = 2 * Math.PI * hz * i / 48000; s += v * Math.sin(w); c += v * Math.cos(w); } return n ? (20 * Math.log10(2 * Math.hypot(s, c) / n + 1e-9)).toFixed(0) + ' dB' : 'nothing'; };
console.log((n / 48000).toFixed(1) + ' s recorded | 440 Hz ' + at(440) + ' | 880 Hz ' + at(880));
'@ $out
}
Stop-Process $a, $b -ErrorAction SilentlyContinue
exit 0
