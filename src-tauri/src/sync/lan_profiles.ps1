# Read only. Report explicit inbound TCP blocks for this executable, not a
# general verdict on network reachability. Run without elevation or user input.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$profiles = @(Get-NetConnectionProfile)
$policy = New-Object -ComObject HNetCfg.FwPolicy2
$blocks = @($policy.Rules | Where-Object {
    $_.Enabled -and $_.Direction -eq 1 -and $_.Action -eq 0 -and
    $_.Protocol -in 6,256 -and $_.ApplicationName -eq $env:ARMORY_CHECK_EXE -and
    $_.LocalAddresses -eq '*' -and $_.RemoteAddresses -eq '*' -and
    $_.InterfaceTypes -eq 'All' -and !$_.Interfaces -and !$_.ServiceName -and
    ($_.Protocol -eq 256 -or ($_.RemotePorts -eq '*' -and
        ($_.LocalPorts -eq '*' -or $_.LocalPorts -eq $env:ARMORY_CHECK_PORT)))
})
$results = foreach ($profile in $profiles) {
    $mask = switch ($profile.NetworkCategory.ToString()) {
        'Public' { 4 }
        'Private' { 2 }
        'DomainAuthenticated' { 1 }
    }
    if (!$mask) { continue }
    $blocked = $policy.FirewallEnabled($mask) -and
        @($blocks | Where-Object { $_.Profiles -band $mask }).Count -gt 0
    foreach ($address in Get-NetIPAddress -InterfaceIndex $profile.InterfaceIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue) {
        [PSCustomObject]@{
            ip = $address.IPAddress
            adapter = $profile.InterfaceAlias
            profile = $profile.NetworkCategory.ToString()
            blocked = $blocked
        }
    }
}
ConvertTo-Json -InputObject @($results) -Compress
