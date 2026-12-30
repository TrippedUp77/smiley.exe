# Security Policy

Smiley is open source, and user control is a core design goal. Security should be verifiable rather than based solely on trust in a maintainer.

## Reporting a vulnerability

Please use GitHub's **private vulnerability reporting** for suspected security or privacy vulnerabilities:

1. Open the repository's [Security advisories page](https://github.com/TrippedUp77/smiley.exe/security/advisories).
2. Select **Report a vulnerability**.
3. Include the affected Smiley version, the operating system version, impact, and minimal reproduction steps on your own test system.

Please do not put exploit details, credentials, tokens, personal files, or other sensitive data in a public issue. Redact logs and include only the information necessary to reproduce the issue. Test only on systems you own or have permission to test. Ordinary non-security bugs can be filed in [Issues](https://github.com/TrippedUp77/smiley.exe/issues).

Reports will be reviewed and handled privately where practical, with fixes and advisories communicated publicly once appropriate. Smiley is an early-stage independent project; no guaranteed response time or bounty is promised.

## Release and update security

- The official distribution channel is this [GitHub repository](https://github.com/TrippedUp77/smiley.exe/releases). Download from the official release page, not reuploads.
- The updater checks for newer, eligible official releases via HTTPS. Installed copies can automatically stage an eligible release and install it on the next normal start with both roles closed. The updater rechecks official metadata and verifies installer length and GitHub-published SHA-256 before execution. Manual installation during a session requires confirmation. From 0.4.1 onward, the prior version stays selected until the replacement roles are ready. Upgrades initiated by older versions retain their original update protocol.
- Published SHA-256 checksums help detect changed or incorrect downloads. The current installer is **unsigned**; checksums and HTTPS are not an independent code-signing guarantee, and cannot establish that a binary is harmless.
- Normal installation is per user. Previous binaries are kept for rollback. Smiley contains no built-in remote-control or telemetry-upload feature.
- The source and release history are public, so anyone can inspect how the engine and updater work.

## Wallpaper trust

Imported native applications run as the user who launches them. The process supervision used by Smiley is not a security sandbox, and web wallpapers can access the network. Smiley requires explicit trust for web and native packages, checks the package fingerprint before launch, and restricts several WebView2 capabilities. These measures reduce risk but do not make arbitrary third-party content safe.

Never approve a package you do not trust. Avoid running Smiley or imported wallpaper applications with unnecessary elevated permissions.

## Supported releases

Smiley is an early-stage open-source project. Security fixes will target the latest maintained release candidate or stable version; older packages remain available for rollback but are not guaranteed continued fixes. See [current releases](https://github.com/TrippedUp77/smiley.exe/releases) for available updates.

See also the [Privacy Policy](PRIVACY.md).
