# Security

Colima Desk runs `colima`, `docker` and `kubectl` on your machine and talks to the Docker socket of your Colima machines. It sends nothing over the network except Docker Hub image search and tags (the Pull Image sheet) and the daily update check on its signed Sparkle feed.

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting (the Security tab of the repository, "Report a vulnerability"). Include the version, macOS version, what you did and what happened. We aim to answer within a week and to fix confirmed problems before they are disclosed.

## Supported versions

Only the latest release.
