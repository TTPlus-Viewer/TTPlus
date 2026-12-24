# TT+ client for Windows x64

This is an independent fork of Aurora Viewer 0.9.15. It is not an official release of the original project. The upstream project is https://github.com/Aurora-Viewer/Aurora-Viewer. See NOTICE.md for attribution, the changes and their date, TRADEMARKS.md for branding rules and LICENSE for GPL version 3. The client is provided under GPL-3.0-or-later, without warranty. Bundled components retain their own terms.

## Build and install

Use Windows 10 or 11 x64, rustup with the MSVC toolchain specified in rust-toolchain.toml, Visual Studio C++ Build Tools, the Windows SDK, CMake, NASM, the .NET Framework 4.x compiler and Windows PowerShell. Use a short writable path. Cargo downloads locked dependencies on the first build. Vulkan support is required at runtime.

Run this in PowerShell from the extracted directory.

    .\Build-Windows.ps1
    .\Install-Portable.ps1 -Destination C:\TTPlusClient

Use a new destination. Start TT+.exe from that folder. For the installer see TTPlus-Setup/README.txt in the repository.

## Contact and privacy

For support or privacy requests, email [contact@ttplus.download](mailto:contact@ttplus.download). See the [privacy notice](https://ttplus.download/privacy/). Please keep personal data out of public issues. Never send passwords, activation codes or chat logs.
