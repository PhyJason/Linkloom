# Read-only. This script runs without elevation only on explicit local request.
$ErrorActionPreference = 'Stop'
$WarningPreference = 'SilentlyContinue'
$ProgressPreference = 'SilentlyContinue'
$env:PSModulePath = $PSHOME + '\Modules'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
@NETWORK_IDENTITY@
try {
    Import-Module ($PSHOME + '\Modules\NetConnection\NetConnection.psd1')
    $profiles = @(Get-NetConnectionProfile)
    $types = @($profiles | ForEach-Object { [string]$_.NetworkCategory })
    if ($types -contains 'Private') { 'private' }
    if ($types -contains 'Public') { 'public' }
    if ($types -contains 'DomainAuthenticated') { 'domain' }
    'profiles'
} catch { 'profile-unavailable' }
if ($env:LINKLOOM_PORTS_OK -ne '1') {
    try {
        Import-Module ($PSHOME + '\Modules\NetTCPIP\NetTCPIP.psd1')
        $ours = [int]$env:LINKLOOM_PID
        $owners = @()
        try { $owners += @(Get-NetTCPConnection -LocalPort 47830 -State Listen | Select-Object -ExpandProperty OwningProcess) } catch {}
        try { $owners += @(Get-NetUDPEndpoint -LocalPort 47830 | Select-Object -ExpandProperty OwningProcess) } catch {}
        foreach ($owner in @($owners | Sort-Object -Unique | Where-Object {$_ -and $_ -ne $ours} | Select-Object -First 4)) {
            $proc = Get-Process -Id $owner -ErrorAction SilentlyContinue
            if ($proc) {
                $name = $proc.ProcessName -replace '[^a-zA-Z0-9_. ()-]',''
                if ($name.Length -gt 96) { $name = $name.Substring(0,96) }
                'port-owner ' + $owner + ' ' + $name
            }
        }
    } catch { 'ports-unavailable' }
}
try {
    $public = @($profiles | Where-Object NetworkCategory -eq 'Public' | Select-Object -First 8)
    if ($public.Count) {
        Import-Module ($PSHOME + '\Modules\NetAdapter\NetAdapter.psd1')
        Import-Module ($PSHOME + '\Modules\NetTCPIP\NetTCPIP.psd1')
        $physical = @(Get-NetAdapter -Physical)
        foreach ($profile in $public) {
            $identity = Get-LanProfileIdentity $profile $physical
            if ($identity) { 'candidate ' + ($identity | ConvertTo-Json -Compress) }
        }
    }
} catch { 'candidates-unavailable' }
function MatchesPort($values) {
    foreach ($v in $values) {
        if ($v -eq 'Any' -or $v -eq '47830') { return $true }
        if (($v -match '^(\d+)-(\d+)$') -and ([int]$Matches[1] -le 47830) -and ([int]$Matches[2] -ge 47830)) { return $true }
    }
    return $false
}
try {
    Import-Module ($PSHOME + '\Modules\NetSecurity\NetSecurity.psd1')
    $fw = Get-NetFirewallProfile -PolicyStore ActiveStore -Name Private
    if ($fw.Enabled -eq 'False') { 'disabled' }
    if ($fw.AllowLocalFirewallRules -eq 'False' -or $fw.AllowInboundRules -eq 'False') { 'restricted' }
    if ($fw.DefaultOutboundAction -eq 'Block') { 'outbound' }
    $found = @{}
    $app = $env:LINKLOOM_PROGRAM -replace '^\\\\\?\\',''
    if (!$app) { exit 2 }
    try { $filters = @(Get-NetFirewallApplicationFilter -PolicyStore ActiveStore -Program $app) }
    catch {
        if ($_.CategoryInfo.Category -ne 'ObjectNotFound') { throw }
        $filters = @()
    }
    foreach ($filter in $filters) {
        foreach ($r in @($filter | Get-NetFirewallRule)) {
            if ($r.Enabled -ne 'True') { continue }
            $p = $r | Get-NetFirewallPortFilter
            $tcp = @('Any','TCP','6') -contains [string]$p.Protocol
            $udp = @('Any','UDP','17') -contains [string]$p.Protocol
            if ($r.Direction -eq 'Outbound') {
                if ($r.Action -eq 'Block' -and ($tcp -or $udp) -and (MatchesPort $p.RemotePort)) { $found['deny-out'] = 1 }
                continue
            }
            if (!(MatchesPort $p.LocalPort)) { continue }
            if ($r.Action -eq 'Block' -and ($tcp -or $udp)) { $found['deny-in'] = 1 }
            if ($r.Action -eq 'Allow' -and [string]$r.Profile -match 'Private|Any') {
                if ($tcp) { $found['tcp'] = 1 }
                if ($udp) { $found['udp'] = 1 }
            }
        }
    }
    $found.Keys
    'checked'
} catch { 'rules-unavailable' }
