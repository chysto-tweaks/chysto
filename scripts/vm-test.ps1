<#
Runs the catalog against a real Windows inside the Hyper-V test machine and
says what held and what came back. The tweaks are never applied to the PC this
runs on: the runner (engine/examples/vm_test.rs) refuses to write anywhere but
a Hyper-V guest that carries the TEST-VM mark.

    pwsh scripts/vm-test.ps1 -Account D:\vm\vm-account.txt              # every tweak
    pwsh scripts/vm-test.ps1 -Account D:\vm\vm-account.txt -What gamer  # a set, or tweak ids separated by commas

Needs an elevated shell and the machine described in docs/TESTING.md.
The account file holds the line `password: <the VM user's password>`.
#>
param(
    [string]$What = 'all',
    [string]$VmName = 'chysto-test',
    [string]$Checkpoint = 'ready',
    [string]$User = 'tester',
    [string]$Account = $env:CHYSTO_VM_ACCOUNT,
    [string]$Out = (Join-Path $PSScriptRoot '..\vm-runs')
)
$ErrorActionPreference = 'Stop'
if (-not $Account -or -not (Test-Path $Account)) { throw 'Pass -Account <file>, or set CHYSTO_VM_ACCOUNT: the file with the VM password.' }
$repo = Resolve-Path (Join-Path $PSScriptRoot '..')
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path

$password = ((Get-Content $Account) -match '^password: ')[0] -replace '^password: ', ''
$credential = New-Object System.Management.Automation.PSCredential($User, (ConvertTo-SecureString $password -AsPlainText -Force))
function In-Vm([scriptblock]$Script, $ArgumentList = @()) {
    Invoke-Command -VMName $VmName -Credential $credential -ScriptBlock $Script -ArgumentList $ArgumentList -ErrorAction Stop
}
function Wait-Desktop([int]$Seconds = 420, $After = $null) {
    $until = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $until) {
        try {
            $now = In-Vm { [pscustomobject]@{ boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime; shell = @(Get-Process explorer -ErrorAction SilentlyContinue).Count } }
            if ($now.shell -ge 1 -and (-not $After -or $now.boot -gt $After)) { return }
        } catch {}
        Start-Sleep -Seconds 10
    }
    throw "the VM did not reach its desktop in $Seconds s"
}
# Windows shuts itself down, so everything written reaches the disk. Restart-VM
# would cut the power and lose registry writes that were not flushed yet.
function Restart-Cleanly {
    $before = In-Vm { (Get-CimInstance Win32_OperatingSystem).LastBootUpTime }
    try { In-Vm { Restart-Computer -Force } } catch {}
    Wait-Desktop -After $before
    Start-Sleep -Seconds 40
}
function Run([string]$Name, [string[]]$Arguments) {
    $r = In-Vm { param($a) $o = & 'C:\chysto-test\vm_test.exe' 'C:\chysto-test' @a 2>&1; [pscustomobject]@{ exit = $LASTEXITCODE; text = ($o | ForEach-Object { "$_" }) -join "`n" } } (, $Arguments)
    [System.IO.File]::WriteAllText((Join-Path $Out "$Name.json"), $r.text)
    if ($r.exit -ne 0) { throw "vm_test $($Arguments -join ' ') exited $($r.exit): $($r.text)" }
    $r.text | ConvertFrom-Json
}
function Same($a, $b) { ($a | ConvertTo-Json -Compress -Depth 8) -eq ($b | ConvertTo-Json -Compress -Depth 8) }

Write-Host 'Building the runner...'
# Linked statically: a clean Windows has no Visual C++ runtime.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --quiet --manifest-path (Join-Path $repo 'engine\Cargo.toml') --example vm_test --target-dir (Join-Path $Out 'build')
if ($LASTEXITCODE -ne 0) { throw 'the runner did not build' }
$env:RUSTFLAGS = $null

Write-Host "Restoring $VmName to the checkpoint '$Checkpoint'..."
Restore-VMSnapshot -VMName $VmName -Name $Checkpoint -Confirm:$false
if ((Get-VM $VmName).State -ne 'Running') { Start-VM $VmName }
Wait-Desktop
$session = New-PSSession -VMName $VmName -Credential $credential
try {
    Invoke-Command -Session $session { New-Item -ItemType Directory -Force 'C:\chysto-test' | Out-Null; New-Item -ItemType File -Force 'C:\chysto-test\TEST-VM' | Out-Null; Remove-Item 'C:\chysto-test\journal.json' -ErrorAction SilentlyContinue }
    Copy-Item (Join-Path $Out 'build\release\examples\vm_test.exe') 'C:\chysto-test\vm_test.exe' -ToSession $session -Force
} finally { Remove-PSSession $session }

$base = Run '1-baseline' @('snapshot')
Write-Host "Applying: $What"
$applied = Run '2-apply' @('apply', $What)
Restart-Cleanly
$held = Run '3-after-restart' @('snapshot')
Write-Host 'Rolling back...'
$rollback = Run '4-rollback' @('revert')
$end = Run '5-after-rollback' @('snapshot')

$lost = @($applied | Where-Object { $_.result -eq 'applied' -and $held.tweaks.($_.tweak) -ne 'on' })
$broken = @($applied | Where-Object { $_.result -in 'failed', 'error', 'unknown' })
$left = @($end.targets.PSObject.Properties | Where-Object { -not (Same $_.Value $base.targets.($_.Name)) })
$good = @($applied | Where-Object { $_.result -eq 'applied' -and $held.tweaks.($_.tweak) -eq 'on' -and $end.tweaks.($_.tweak) -eq $base.tweaks.($_.tweak) })

Write-Host ''
Write-Host "Windows build $($base.build), edition $($base.edition)"
Write-Host ('Applied: ' + (($applied | Group-Object result | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ', '))
Write-Host "Held after a restart and came back on rollback: $($good.Count) of $(@($applied | Where-Object result -eq 'applied').Count)"
$broken | ForEach-Object { Write-Host "  did not apply: $($_.tweak): $($_.message)$($_.failure | ConvertTo-Json -Compress -Depth 6)" }
$lost | ForEach-Object { Write-Host "  not on after the restart: $($_.tweak) is $($held.tweaks.($_.tweak))" }
@($rollback.failed) | Where-Object { $_ } | ForEach-Object { Write-Host "  not put back: $($_.target): $($_.message)" }
$left | ForEach-Object { Write-Host "  differs from the start: $($_.Name): $($base.targets.($_.Name) | ConvertTo-Json -Compress -Depth 6) -> $($_.Value | ConvertTo-Json -Compress -Depth 6)" }
Write-Host "Verified: $(($good.tweak | Sort-Object) -join ', ')"
Write-Host "What the runner printed is in $Out"
if ($broken -or $lost -or $left) { exit 1 }