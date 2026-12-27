# TT+ client for Windows x64

This is an independent fork of Aurora Viewer 0.9.15. It is not an official release of the original project. The upstream project is https://github.com/Aurora-Viewer/Aurora-Viewer. See NOTICE.md for attribution, the changes and their date, TRADEMARKS.md for branding rules and LICENSE for GPL version 3. The client is provided under GPL-3.0-or-later, without warranty. Bundled components retain their own terms.

## Build and install

Use Windows 10 or 11 x64, rustup with the MSVC toolchain specified in rust-toolchain.toml, Visual Studio C++ Build Tools, the Windows SDK, CMake, NASM, the .NET Framework 4.x compiler and Windows PowerShell. Use a short writable path. Cargo downloads locked dependencies on the first build. Vulkan support is required at runtime.

Run this in PowerShell from the extracted directory.

    .\Build-Windows.ps1
    .\Install-Portable.ps1 -Destination C:\TTPlusClient

Use a new destination. Start TT+.exe from that folder. For the installer see TTPlus-Setup/README.txt in the repository.

## Optional Early Access translation service

The viewer remains free to use. Early Access provides early use of hosted translation on one PC for US$10 or L$2,500 per 30 days, with 500 units per cycle. After approval, the team checks the payment manually and emails a single-use activation code. Billing is manual.

Contact us to renew. Early renewal preserves the current balance until the original expiry. The next 30-day cycle then starts with 500 units. Unused units expire. An expired license restarts when renewal is confirmed. No discretionary refunds are offered. Mandatory rights, including applicable withdrawal and conformity remedies, remain unaffected.

Your User ID helps us locate your license. You may remove it from reports before sending. Keep payment details and receipts private. Read the [Early Access terms](https://ttplus.download/privacy/#terms) before paying.

## Pilot avatar management

Open My account from License to review avatar activity. For the pilot licenses, TT+ records avatar UUIDs, account names, activity times and credits used. The license holder and staff can review these records. They are scheduled for deletion within 90 days after the service ends.

## Contact and privacy

For support or privacy requests, email [contact@ttplus.download](mailto:contact@ttplus.download). See the [privacy notice](https://ttplus.download/privacy/). Please keep personal data out of public issues. Never send passwords, activation codes or chat logs.
