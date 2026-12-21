# Security policy

ScanX downloads page images from web pages you point it at and writes CBZ, PDF and image files to your
disk. We take vulnerabilities in that code seriously — especially anything that could let a malicious web
page or a crafted CBZ file affect your computer.

## Supported versions

Security fixes are made on the latest released version. Please check that the issue still exists in the
[latest release](https://github.com/hyperdel/ScanX/releases/latest) (`ScanX --version`) before reporting.

| Version | Supported |
| --- | --- |
| 1.0.x (latest) | Yes |
| Older | No — please update first |

## Reporting a vulnerability

**Do not open a public issue, discussion or pull request for a security problem.**

Use GitHub's private vulnerability reporting: open the repository's **Security** tab and choose
**Report a vulnerability**. That creates a private advisory visible only to you and the maintainer.

Please include:

- the ScanX version, operating system and how you ran it (window, command line, installed or portable);
- a description of the problem and its impact;
- steps to reproduce, ideally with a minimal URL, HTML snippet or CBZ file (never send content you are not
  allowed to share, and do not include personal data);
- any suggested fix, if you have one.

You can expect an acknowledgement within a few days and an assessment of severity and next steps after
that. Fixes are released as a new version with credit in the release notes unless you prefer to stay
anonymous. Please give us a reasonable window to ship a fix before publishing details.

## What is in scope

- Memory-safety or crash bugs reachable from a web page, an image, a CBZ file or command-line arguments
  (for example panics or excessive memory use caused by crafted input).
- Path traversal or writing files outside the chosen output folder (for example through `--name`, archive
  entry names, or a CBZ being read).
- Command injection or unsafe argument handling when ScanX launches a local browser for `--render` /
  `SCANX_BROWSER`.
- Weaknesses in how the release pipeline builds or publishes binaries (`.github/workflows/`,
  `packaging/`), or a released asset that does not match its published `SHA256SUMS.txt`.
- TLS or certificate-validation problems in the HTTP client.

## What is not in scope

- Copyright, website terms of service or the legality of downloading specific content. ScanX does not
  bypass paywalls, logins or DRM, and reports about sites that block it are not security issues.
- "Warnings" that the Windows installer or macOS app is unsigned or not notarized — this is documented in
  the README, and the checksums in the release let you verify what you downloaded.
- Vulnerabilities in third-party sites, browsers, or e-readers that ScanX talks to or produces files for,
  unless ScanX's own handling is at fault.
- Findings that require an attacker to already control your machine or your ScanX installation folder.

## Safe use

- Download ScanX only from the [official releases](https://github.com/hyperdel/ScanX/releases) and compare
  the SHA-256 of the file with `SHA256SUMS.txt` from the same release:
  `certutil -hashfile ScanX-Setup.exe SHA256` (Windows), `shasum -a 256 ScanX.dmg` (macOS),
  `sha256sum ScanX-x86_64.AppImage` (Linux).
- Only download content you have the right to save.
- ScanX has no telemetry and sends no data anywhere except the page and image URLs you give it.
