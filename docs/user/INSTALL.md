# Installing FloorConvert

## Requirements

- Windows 10 or 11, 64-bit.
- Microsoft Edge WebView2 Runtime. It is part of current Windows; if it is missing, the
  installer's bootstrapper downloads it, which needs an internet connection once.
- No Python, developer tools or graphics card drivers beyond the system's own.

## Install

1. Run `FloorConvert_<version>_x64-setup.exe`.
2. The current build is **not code signed**, so Windows SmartScreen shows a warning.
   Check the file against the published `SHA256SUMS.txt` before choosing
   **More info → Run anyway**:

   ```powershell
   Get-FileHash .\FloorConvert_0.1.0_x64-setup.exe -Algorithm SHA256
   ```

3. Choose to install for yourself or for all users.

`.fcproj` files open in FloorConvert after installation.

## Uninstall

Use **Settings → Apps**. Your projects and exports are not touched. Recovery copies and
the license are kept in `%APPDATA%\com.velqor.floorconvert`; delete that folder to remove
them too.
