# TT+ client for Windows x64

[![Windows source build](https://github.com/TTPlus-Viewer/TTPlus/actions/workflows/windows.yml/badge.svg)](https://github.com/TTPlus-Viewer/TTPlus/actions/workflows/windows.yml)
[Security and trust](https://ttplus.download/security/) · [Verify downloads and review the build process](WINDOWS_RELEASE.md)

**[Project maintainer](https://ttplus.download/security/#maintainer)** · Gabriele Vitulano, Italy · [contact@ttplus.download](mailto:contact@ttplus.download)

TT+ Viewer is free to download, use and update. No purchase or subscription is required. Only the optional hosted AI translation service uses credits. Additional credits are available for L$ in Second Life. You can keep using the viewer with a zero balance.

This is an independent fork of Aurora Viewer 0.9.15. It is not an official release of the original project. The upstream project is https://github.com/Aurora-Viewer/Aurora-Viewer. See NOTICE.md for attribution, the changes and their date, TRADEMARKS.md for branding rules and LICENSE for GPL version 3. The client is provided under GPL-3.0-or-later, without warranty. Bundled components retain their own terms.

[Download TT+ for Windows](https://ttplus.download/download/) · [Code signing policy](CODE_SIGNING.md) · [Privacy policy](https://ttplus.download/privacy/)

The Windows 1.0.2 installer and the executables inside the ZIP have no Authenticode signature. The GitHub Actions workflow builds from source for verification. It does not publish releases or sign files.

### Build provenance

- [Public release sources at v1.0.2](https://github.com/TTPlus-Viewer/TTPlus/tree/v1.0.2) · [Upstream baseline v0.9.15](https://github.com/Aurora-Viewer/Aurora-Viewer/tree/v0.9.15)
- [Successful Windows verification build](https://github.com/TTPlus-Viewer/TTPlus/actions/runs/52951644065) · [Changes since the published release](https://github.com/TTPlus-Viewer/TTPlus/compare/v1.0.2...fd55221d553a50e87c33748ad562a444554b7e90)

The verification build adds companion metadata. It is not a byte-for-byte reconstruction of the existing downloads. The Windows installer is outside the scope of this build.

## Build and install

Use Windows 10 or 11 x64, rustup with the MSVC toolchain specified in rust-toolchain.toml, Visual Studio C++ Build Tools, the Windows SDK, CMake, NASM, the .NET Framework 4.x compiler and Windows PowerShell. Use a short writable path. Cargo downloads locked dependencies on the first build. Vulkan support is required at runtime.

Run this in PowerShell from the extracted directory.

    .\Build-Windows.ps1
    .\Install-Portable.ps1 -Destination C:\TTPlusClient

Use a new destination. Start TT+.exe from that folder. For the installer see TTPlus-Setup/README.txt in the repository.

## Optional translation credits

Free is assigned on first sign-in. Enter the TT ID shown under Translator → My account at the in-world vendor using the same avatar. Purchases add to your existing balance without expiry. Plus lasts until the balance reaches zero.

[Visit the store](https://ttplus.download/store/) with an avatar linked to your TT ID. Choose a pack and enter your TT ID before paying. On your first purchase, use **Add referral** to enter a friend's code before payment. You each receive 5% extra, rounded to the nearest credit. Find your own code in the personal area under Referrals.

| Credits | Price | Referral bonus each |
| ---: | ---: | ---: |
| 100 | L$500 | 5 |
| 250 | L$1,100 | 13 |
| 500 | L$2,000 | 25 |
| 1,000 | L$3,800 | 50 |
| 2,500 | L$8,500 | 125 |
| 5,000 | L$16,000 | 250 |

Each translated incoming or outgoing message uses one credit. Profile translations use one credit per 500 characters, rounded up. Messages left untranslated cost nothing.

No discretionary refunds are offered. Mandatory rights, including applicable withdrawal and conformity remedies, remain unaffected.

Your User ID helps us locate your TT+ account. You may remove it from reports before sending. Keep payment details and receipts private. Read the [service terms](https://ttplus.download/terms/) before paying.

## Avatar management

Open My account → Personal area to review avatar activity. TT+ records avatar UUIDs, account names, activity times and credits used. The license holder and staff can review these records. They are scheduled for deletion within 90 days after the service ends.

## Contact and privacy

For support or privacy requests, email [contact@ttplus.download](mailto:contact@ttplus.download). See the [privacy notice](https://ttplus.download/privacy/). Please keep personal data out of public issues. Never send passwords, activation codes or chat logs.

[Privacy](PRIVACY.md) · [Data flows](DATA-FLOWS.md) · [Security](SECURITY.md)
