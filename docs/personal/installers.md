# Installing the editor on other computers

The workflow `.github/workflows/personal-installers.yml` builds an installer for Mac and one for
Windows. Nothing is signed, published or paid for, and no presets, profiles, LUTs, raws or catalogs
go into the package (the scripts package only the app, its licence files and its fonts).

## Get the files (one action per line)

1. Open https://github.com/marzm23-cyber/lightcraft/actions/workflows/personal-installers.yml
2. Click **Run workflow** (right side), keep the branch, pick the Mac type, click the green **Run workflow**.
   - `aarch64` is for Macs from late 2020 on (M1, M2, M3, M4). `universal` also covers older Intel Macs.
3. Wait about 30 to 60 minutes, then click the finished run (a green check).
4. Scroll to **Artifacts** at the bottom. Click `marcellus-editor-mac-...` and `marcellus-editor-windows-x64` to download two zip files. You need to be signed in to GitHub as marzm23-cyber.
5. Unzip each. Copy the `.dmg` and the `.msi` to the other computers (USB stick, AirDrop, cloud drive).

Artifacts are kept for 30 days; run the workflow again for a fresh build.

## Install on a Mac

1. Double-click the `.dmg`, drag **LightCraft** into **Applications**.
2. Open Applications, right-click (or Control-click) **LightCraft**, choose **Open**, then click **Open** in the warning. Do this only the first time.
3. If macOS still refuses: System Settings > Privacy & Security > scroll down > **Open Anyway**.

Why the warning: the app is not signed with a paid Apple developer certificate.

## Install on Windows

1. Double-click the `.msi`.
2. If a blue "Windows protected your PC" box appears, click **More info**, then **Run anyway**.
3. Click through the installer. Prefer no installer? Unzip the `-portable.zip` and run `lightcraft.exe`.

Why the warning: the installer is not signed with a paid code-signing certificate.

## Notes

- The app is still named **LightCraft** in the Dock, Start menu and file names. "Marcellus' Editor" shows in the top bar inside the window. Renaming the app itself is a separate decision.
- The Mac build uses the same packaging script as upstream (`packaging/macos/package.sh`), the Windows build uses `packaging/windows/package.ps1`.
- Not tested on a real runner yet: the first run is the test. If it fails, the log in the run page names the step.
