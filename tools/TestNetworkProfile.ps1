# Runs the production script in a child with all Net* commands mocked.
# No administrator prompt, no actual network profile or firewall changes.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$source = Get-Content -LiteralPath (Join-Path $root 'src\firewall.rs') -Raw -Encoding UTF8
$production = [regex]::Match($source,'(?s)const SCRIPT: &str = r#"(.*?)"#;').Groups[1].Value
if (!$production) { throw 'Cannot locate elevated script' }
$identity = Get-Content -LiteralPath (Join-Path $root 'src\network_identity.ps1') -Raw -Encoding UTF8
$stubs = @'
param([string]$Case)
$ErrorActionPreference = 'Stop'
$profile = [pscustomobject]@{
    InterfaceIndex=25; NetworkCategory='Public'; Name='Fixture Wi-Fi'; InterfaceAlias='Fixture Adapter'; InstanceID='fixture-1'
}
$other = [pscustomobject]@{InterfaceIndex=26;NetworkCategory='Public'; Name='Other'}
$adapter = [pscustomobject]@{ifIndex=25;Status='Up';InterfaceGuid='fd251111-1111-4444-8f97-000000000000'}
$rules = @{}
$pwshPath = [Diagnostics.Process]::GetProcessById($PID).MainModule.FileName
function Import-Module { param($Name) }
function Get-NetAdapter { param([switch]$Physical) $adapter }
function Get-NetIPAddress {
    param($AddressFamily,$InterfaceIndex)
    if ($InterfaceIndex -eq 25 -and $AddressFamily -eq 'IPv4') {
        [pscustomobject]@{AddressState='Preferred';IPAddress='192.168.12.6'}
    }
}
function Get-NetConnectionProfile {
    param($InterfaceIndex)
    if ($InterfaceIndex -eq 25) { $profile }
    elseif ($InterfaceIndex -eq 26) { $other }
    elseif (!$InterfaceIndex) { $profile; $other }
}
function Set-NetConnectionProfile {
    param($InputObject,$NetworkCategory)
    if ($InputObject -ne $profile) { throw 'Wrong profile' }
    [void]$log.Add("set:$NetworkCategory")
    $InputObject.NetworkCategory = $NetworkCategory
    if ($Case -eq 'rollback' -and $NetworkCategory -eq 'Private') { throw 'injected failure after mutation' }
    if ($Case -eq 'rollback-failure') { throw 'injected failure after mutation' }
}
function Get-NetFirewallProfile {
    param($PolicyStore,$Name)
    [pscustomobject]@{ Enabled='True'; AllowLocalFirewallRules='True'; AllowInboundRules='True' }
}
function Get-NetFirewallRule {
    param($PolicyStore,$Name)
    if ($Name) { $rules[$Name] } else { $rules.Values }
}
function New-NetFirewallRule {
    param($PolicyStore,$Name,$DisplayName,$Description,$Enabled,$Action,$Direction,$Profile,$RemoteAddress,$EdgeTraversalPolicy,$Protocol,$LocalPort,$Program)
    if ($Profile -ne 'Private' -or $RemoteAddress -ne 'LocalSubnet' -or $LocalPort -ne 47830 -or $Program -ne $pwshPath) {
        throw 'Overbroad rule'
    }
    if ($Case -eq 'rule-failure' -and $Protocol -eq 'UDP') { throw 'injected rule failure' }
    $rules[$Name] = [pscustomobject]@{
        Name=$Name;Description=$Description;Enabled=$Enabled;Action=$Action;Direction=$Direction;Profile=$Profile
        RemoteAddress=$RemoteAddress;EdgeTraversalPolicy=$EdgeTraversalPolicy;Protocol=$Protocol;LocalPort="$LocalPort";Program=$Program
    }
    [void]$log.Add("add:$Protocol")
}
function Get-NetFirewallApplicationFilter { param([Parameter(ValueFromPipeline)]$Rule) process { $Rule } }
function Get-NetFirewallPortFilter { param([Parameter(ValueFromPipeline)]$Rule) process { $Rule } }
function Get-NetFirewallAddressFilter { param([Parameter(ValueFromPipeline)]$Rule) process { $Rule } }
function Remove-NetFirewallRule {
    param([Parameter(ValueFromPipeline)]$Rule,[switch]$Confirm)
    process {
        [void]$log.Add("remove:$($Rule.Protocol)")
        $rules.Remove($Rule.Name)
    }
}
$log = [Collections.Generic.List[string]]::new()
'@
$runner = @'
$sha = [Security.Cryptography.SHA256]::Create()
$bytes = [Text.Encoding]::UTF8.GetBytes($pwshPath.ToUpperInvariant())
$exeHash = [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')
$fingerprint = (Get-LanProfileIdentity $profile @($adapter)).fingerprint
$sha.Dispose()
if ($Case -eq 'stale') { $profile.InstanceID = 'fixture-2' }
$body = $body.Replace('@PID@', [string]$PID).Replace('@ADD@','true').Replace('@HASH@',$exeHash).
    Replace('@INDEX@','25').Replace('@FINGERPRINT@',$fingerprint)
# Convert only explicit script exit codes into data, so assertions can run.
$body = [regex]::Replace($body, '\bexit (\d+)\b', 'throw ''code:$1''')
try { & ([scriptblock]::Create($body)); throw 'missing status' }
catch {
    if ($_.Exception.Message -notmatch '^code:(\d+)$') { throw }
    $code=[int]$Matches[1]
}
$want = @{
    success=@(0,'add:TCP,add:UDP,set:Private','Private',2)
    stale=@(17,'','Public',0)
    'rule-failure'=@(19,'add:TCP,remove:TCP','Public',0)
    rollback=@(19,'add:TCP,add:UDP,set:Private,set:Public,remove:TCP,remove:UDP','Public',0)
    'rollback-failure'=@(18,'add:TCP,add:UDP,set:Private,set:Public,remove:TCP,remove:UDP','Public',0)
}[$Case]
if ($code -ne $want[0] -or ($log -join ',') -ne $want[1] -or $profile.NetworkCategory -ne $want[2] -or
    $rules.Count -ne $want[3] -or $other.NetworkCategory -ne 'Public') {
    throw "Unexpected result: $Case ($code) $($log -join ',') $($profile.NetworkCategory) $($rules.Count)"
}
Write-Output "$Case OK ($code)"
'@
$qa = Join-Path $root '.qa'
[void][IO.Directory]::CreateDirectory($qa)
$fixture = Join-Path $qa ('network-profile-' + [guid]::NewGuid().ToString('N') + '.ps1')
# The helper is evaluated both in the mock discovery context and in the command.
$body = $production.Replace('@NETWORK_IDENTITY@',$identity)
$full = $stubs + "`r`n" + $identity + "`r`n" + '$body = @' + "'" + "`r`n" + $body + "`r`n" + "'@" + "`r`n" + $runner
$errors = $null
$null = [Management.Automation.Language.Parser]::ParseInput($full,[ref]$null,[ref]$errors)
if ($errors) { throw ($errors | Out-String) }
[IO.File]::WriteAllText($fixture,$full,[Text.UTF8Encoding]::new($true))
try {
    foreach ($case in 'success','stale','rule-failure','rollback','rollback-failure') {
        & "$PSHOME\powershell.exe" -NoProfile -NonInteractive -File $fixture $case
        if ($LASTEXITCODE -ne 0) { throw "Network mock failed: $case" }
    }
} finally {
    Remove-Item -LiteralPath $fixture -ErrorAction SilentlyContinue
}
