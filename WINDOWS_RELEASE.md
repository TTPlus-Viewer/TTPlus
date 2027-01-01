# Windows release verification

**The published Windows 1.0.2 executables are unsigned.** The signing workflow described below is disabled. [Project maintainer](https://ttplus.download/security/#maintainer) · Gabriele Vitulano, Italy · [contact@ttplus.download](mailto:contact@ttplus.download) · [Code signing policy](CODE_SIGNING.md) · [Security and trust](https://ttplus.download/security/) · [Reporting a concern](SECURITY.md)

## Check a download

Use the [official release](https://github.com/TTPlus-Viewer/TTPlus/releases/tag/v1.0.2). In the download directory, run the command matching your file in PowerShell.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\TTPlus-Setup-1.0.2.exe
Get-FileHash -Algorithm SHA256 -LiteralPath .\TTPlus-1.0.2-Windows-x64.zip
```

Compare all 64 characters with [the published digests](https://ttplus.download/security/) and the release asset digest on GitHub. Stop if they differ or Windows blocks the application. Keep Windows security protections enabled. A matching digest checks file integrity. Authenticode identifies the Windows publisher. The TT+ updater independently verifies its signed manifest and package hash.

## Source and dependencies

The [v1.0.2 tag](https://github.com/TTPlus-Viewer/TTPlus/tree/v1.0.2) identifies the released sources. The subsequent [Windows verification build](https://github.com/TTPlus-Viewer/TTPlus/actions/runs/52951644065) checks the source build and product metadata. It did not produce the currently distributed binaries.

Review [Cargo.lock](Cargo.lock), [Rust license notices](THIRD-PARTY-LICENSES.md), [native and asset notices](NOTICE.md), the installed Microsoft VC143 runtime and the companion's .NET Framework references. To inspect the normal Windows dependency graph:

```powershell
cargo tree --locked -p aurora-viewer --features auroratt-activation --target x86_64-pc-windows-msvc -e normal
```

## Candidate workflow (disabled by default)

1. Complete review of the upstream relationship, code, privacy choices, notices, build tools and dependencies. Obtain written approval for the signing scope. Before tagging a future version, align the version in the client, companion, unsigned verification workflow, installer metadata, stable sequence and installer rebuild checks. Include reviewed installer support for the runner's VC143 runtime. The existing 1.0.2 tag is ineligible.
2. Protect the release tag against modification and deletion. Restrict the **signpath-release** environment to approved tags and require human approval in SignPath. Use a submitter-only environment secret named SIGNPATH_API_TOKEN. Configure SIGNPATH_ORGANIZATION_ID, SIGNPATH_PROJECT and SIGNPATH_POLICY there. Enforce file names, TT+ product and exact matching product versions in SignPath. Use separate configurations named windows-client and windows-installer. Only the two client executables belong to the first configuration. The second requires explicit authorization for the setup, including its redistributed dependencies. Never submit the Microsoft DLLs for separate signing.
3. Set repository variables SIGNPATH_PUBLISHER to the approved exact certificate subject and SIGNPATH_REVIEWED_SHA to the full reviewed tag commit. Only after approval, enable SIGNPATH_SIGN_RELEASES. Dispatch [the candidate workflow](.github/workflows/sign-release.yml) on that protected tag with phase client. Build and staging run before the signing job. Only the pinned submission action receives the signing secret. Verify the commit, run, contents and hashes before manually approving.
4. The verification job checks both returned executables, publisher, timestamp and versions. Download signed-client-inputs and compare its hashes with the run summary. On the offline maintainer workstation, sign the exact payload and source digests in a fresh stable update manifest with a new sequence. The offline key never enters Actions. Only the base64 encoding of the public, signed manifest may be provided to the next phase. Release notes in that manifest are public.
5. Once installer signing is independently approved, enable SIGNPATH_SIGN_INSTALLER and dispatch installer on the same tag with the successful client run ID and signed manifest. The workflow rechecks provenance, the pinned update key, signature, expiration, package hashes and client signatures. It assembles the ZIP and installer, tests the setup, requests a separate manual approval and verifies the returned installer. The final review artifact contains distribution files and internal update inputs. Publish only the intended release files after clean-machine testing. Never publish staging artifacts.
6. Disable both switches after the run. Review the final hashes and signatures, check the website and update feed against the final artifacts, and update the status and required attribution only after successful signing. This workflow has no publishing permission. A failure requires a new review. Never substitute unsigned output.

See [SignPath Foundation requirements](https://signpath.org/terms.html) and [GitHub integration](https://docs.signpath.io/trusted-build-systems/github).