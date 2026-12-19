# Installers (Mac and Windows)

**Milestone:** personal installers via GitHub Actions.

**What works:** A manual workflow (`.github/workflows/personal-installers.yml`) runs the repo's own `packaging/macos/package.sh` and `packaging/windows/package.ps1` and keeps the unsigned `.dmg`, `.msi` and portable `.zip` as run artifacts. Steps for Marcellus are in `docs/personal/installers.md`.

**What doesn't:** Not run on a real runner yet (the cloud container has no macOS or Windows). Not signed or notarized, so Gatekeeper and SmartScreen warn once. The app is still named LightCraft outside the window. No release is published and no auto-update.

**Next step:** Run the workflow once from the Actions tab and fix whatever the first run shows.
