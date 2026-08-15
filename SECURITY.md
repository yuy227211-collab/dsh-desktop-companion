# Security policy

## Reporting

Please report vulnerabilities privately through GitHub's Security Advisories
for the eventual public repository. Do not include tokens, private URLs,
credentials, or sensitive logs in a public issue.

## Security boundaries

The companion executes commands from a user-owned local config file. It does
not download commands, accept remote control, collect telemetry, or store
credentials. URL user info and credential-like query parameters are rejected.

Stop and restart are intentionally high-impact local actions. The UI requires
confirmation, and the process stop method acts only on the PID returned by the
configured probe. Users remain responsible for pointing the configuration at a
service they own and are authorized to control.
