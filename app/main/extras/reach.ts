import { execFile, spawn } from 'node:child_process'

// Can a phone on the same network reach this PC? Windows blocks incoming connections when the network is set to
// "Public", or when no firewall rule lets this program in. Both are checked (read-only) when phone drop starts.

interface Reach { profile: 'Private' | 'Public' | 'DomainAuthenticated' | 'unknown'; allowed: boolean }

const ps = (script: string) => new Promise<string>(resolve =>
  // encoded: quotes in a -Command argument do not survive Windows' command-line parsing
  execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64')], { windowsHide: true, timeout: 15000 }, (_e, out) => resolve(String(out).trim())))

/** The active network's type, and whether an enabled inbound "allow" rule covers this program on it. */
export async function checkReach(exe: string): Promise<Reach> {
  const out = await ps(
    '$p = (Get-NetConnectionProfile | Where-Object IPv4Connectivity -ne Disconnected | Select-Object -First 1).NetworkCategory\n' +
    `$exe = '${exe.replace(/'/g, "''")}'\n` +
    // Windows keeps the rule's path in lower case: compare without case
    '$ok = @(Get-NetFirewallApplicationFilter | Where-Object { $_.Program -ieq $exe } | Get-NetFirewallRule | ' +
    'Where-Object { $_.Enabled -eq "True" -and $_.Direction -eq "Inbound" -and $_.Action -eq "Allow" -and ($_.Profile -eq "Any" -or "$($_.Profile)" -match "$p") }).Count -gt 0\n' +
    '"$p|$ok"')
  const [profile, ok] = out.split('|')
  return { profile: (['Private', 'Public', 'DomainAuthenticated'].includes(profile!) ? profile : 'unknown') as Reach['profile'], allowed: ok === 'True' }
}

/**
 * Adds the firewall rule that lets this program take connections on private networks. Windows asks you first
 * (administrator prompt); nothing changes if you say no.
 */
export function allowInFirewall(exe: string) {
  spawn('powershell.exe', ['-NoProfile', '-Command', `Start-Process powershell -Verb RunAs -WindowStyle Hidden -ArgumentList '-NoProfile','-EncodedCommand','${Buffer.from(firewallScript(exe), 'utf16le').toString('base64')}'`],
    { windowsHide: true, detached: true, stdio: 'ignore' }).unref()
}

/**
 * The elevated script (sent encoded, so the path can't break out of its quotes): first the rules this name holds for
 * this exe or for one that is gone (an older Store version, an uninstalled copy), so Allow twice never piles up rules
 * (Pebble Native's own rule, of the same name, stays), then the new one.
 */
export function firewallScript(exe: string): string {
  const q = `'${exe.replace(/'/g, "''")}'`
  return `Get-NetFirewallRule -DisplayName 'Pebble phone drop' -ErrorAction SilentlyContinue | Where-Object { $p = ($_ | Get-NetFirewallApplicationFilter).Program; $p -ieq ${q} -or -not (Test-Path -LiteralPath $p) } | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName 'Pebble phone drop' -Direction Inbound -Action Allow -Profile Private -Program ${q}`
}
