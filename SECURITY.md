# Security

Colima Desk runs on the Mac and on Linux. It runs `colima`, `kubectl` and `ssh` on your computer, talks to the Docker sockets of your
engines (or over SSH or TLS to the remote hosts you added) and keeps no password or key in its files: on Linux a passphrase you choose
to save goes to your desktop's keyring (Secret Service). The only network calls it makes itself are the update check (a signed release
feed on GitHub, checked with an Ed25519 key built into the app before anything is installed), Docker Hub search and tags while you use
the Pull Image sheet, and the version and install downloads of the Install Colima page, as listed under Privacy in the
[README](README.md#privacy).

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting (the Security tab of the repository, "Report a
vulnerability"). Include the Colima Desk version (About > Copy version info), your macOS version or Linux distribution, what you did
and what happened. We aim to answer within a week and to fix confirmed problems before they are disclosed.

## Supported versions

Only the latest release.
