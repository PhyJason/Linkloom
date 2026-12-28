# Shared by the read-only scan and the user-approved elevated operation.
# Count only connected physical adapters with a usable local IPv4 address.
function Get-LanProfileIdentity($profile, $physical) {
    $idx = [uint32]$profile.InterfaceIndex
    $adapter = @($physical | Where-Object { $_.ifIndex -eq $idx -and $_.Status -eq 'Up' })
    $name = [string]$profile.Name
    $alias = [string]$profile.InterfaceAlias
    $instance = [string]$profile.InstanceID
    if ($idx -eq 0 -or $adapter.Count -ne 1 -or !$adapter[0].InterfaceGuid -or
        !$instance -or !$name -or !$alias -or $name.Length -gt 80 -or $alias.Length -gt 80) { return }
    $addresses = @(Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $idx -ErrorAction SilentlyContinue |
        Where-Object {
            if ($_.AddressState -ne 'Preferred') { return $false }
            $octets = ([Net.IPAddress]::Parse($_.IPAddress)).GetAddressBytes()
            return ($octets[0] -eq 10 -or ($octets[0] -eq 172 -and $octets[1] -ge 16 -and $octets[1] -le 31) -or
                ($octets[0] -eq 192 -and $octets[1] -eq 168) -or ($octets[0] -eq 169 -and $octets[1] -eq 254))
        } | ForEach-Object IPAddress | Sort-Object -Unique)
    if (!$addresses.Count -or $addresses.Count -gt 8) { return }
    $identity = ConvertTo-Json -Compress -InputObject @($idx, $name, $alias, $instance, [string]$adapter[0].InterfaceGuid, $addresses)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $fingerprint = [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($identity))).Replace('-','')
    } finally { $sha.Dispose() }
    [PSCustomObject]@{index=$idx;name=$name;alias=$alias;addresses=$addresses;fingerprint=$fingerprint}
}
