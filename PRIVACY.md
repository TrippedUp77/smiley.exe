# Privacy Policy

**Last updated: December 30, 2026 (0.4.1 stable)**

Smiley is a local-first, open-source Windows wallpaper engine. Its purpose is to display and manage wallpapers, not collect information about the people using it.

## What Smiley does not collect

- No Smiley account, advertising identifiers, usage analytics, crash-report uploads, or tracking telemetry.
- No remote-control or remote-administration service for the maintainer.
- No transmission of your wallpaper library, local settings, personal files, mouse movements, or diagnostics to the maintainer.

## What stays on your device

Smiley stores imported wallpaper copies, settings, favorites, per-wallpaper preferences, trusted-package fingerprints, diagnostics, and web wallpaper profiles in `%LOCALAPPDATA%\Smiley`. It can discover an existing Lively or Stillwater library locally to help you migrate. It does not modify the original wallpaper packages during import.

For interactive wallpapers, Smiley uses local mouse movement and supported left-click events to drive the wallpaper. Events are filtered to the desktop before forwarding; Smiley does not record or transmit a history of these events. Pointer forwarding can be disabled in Settings.

You control the library, including deletion of imported copies and their associated local data. See the [README](README.md) for removal and rollback instructions.

## Internet connections

Installed Smiley copies check the official public [GitHub releases](https://github.com/TrippedUp77/smiley.exe/releases) on startup and at most once per hour while running. These are HTTPS requests for release metadata, which may include a separate stable-release lookup; the updater does not send your local library or diagnostics. Ordinary connection information, such as an IP address, is processed by GitHub under its own [privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

Installed copies automatically download eligible installers from GitHub over HTTPS. At the next normal start after Smiley has fully exited, a pending update triggers an additional GitHub metadata request to verify the release before automatic installation. Manual checks and installation remain available. Portable copies skip automatic updates.

## Third-party wallpapers and components

A wallpaper can itself contain executable code or HTML/JavaScript. Smiley asks you to trust web and native packages before running them. Native applications run with your Windows user permissions; they are not fully sandboxed. Web wallpapers run through Microsoft WebView2 and can make network requests. Smiley blocks certain browser capabilities, but cannot guarantee the behavior of third-party content or the WebView2 runtime's own services.

Only use wallpapers from sources you trust. Microsoft and other external services have their own privacy policies.

## Changes and questions

If the way Smiley handles data changes in a future release, this policy and the relevant release notes should be updated to explain it. Read the open-source code and release history in this repository. For security or privacy vulnerabilities, use the private reporting procedure in [SECURITY.md](SECURITY.md). For general questions, use the repository's issue tracker without including personal information.

**Your computer, your wallpapers, your choice.**
