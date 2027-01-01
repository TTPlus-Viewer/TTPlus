# Code signing policy

TT+ is an independently maintained Windows client based on [Aurora Viewer](https://github.com/Aurora-Viewer/Aurora-Viewer). TT+ is distributed under GPL-3.0-or-later. The optional hosted translation service uses paid credits. The service is separate from the public client build.

## Status

See [Windows release verification](WINDOWS_RELEASE.md) for the disabled candidate workflow, scoped signing requests and manual approval steps. Installer signing requires separate clearance.

**The Windows 1.0.2 installer, TT+.exe and TTPlusActivation.exe have no Authenticode signature.** We are working on signing future releases. The signed update manifest and the ZIP checksum are separate from Windows publisher verification.

[Project maintainer](https://ttplus.download/security/#maintainer) · Gabriele Vitulano, Italy · [contact@ttplus.download](mailto:contact@ttplus.download)

## Responsibilities

- Author, committer and reviewer of external contributions — [streetkingsitalia](https://github.com/streetkingsitalia).
- Release and signing approver — [streetkingsitalia](https://github.com/streetkingsitalia).

This is a single-maintainer project. There is no independent second reviewer. Contributors must use multi-factor authentication for repository and signing access. External changes require maintainer review before inclusion. If signing is enabled, every signing request requires explicit manual approval after review of the source revision, dependencies, licenses, workflow and build results. Approval is never automatic.

## Build and verification

[GitHub Actions](https://github.com/TTPlus-Viewer/TTPlus/actions/workflows/windows.yml) compiles the public Windows sources with the pinned Rust toolchain and Cargo lockfile, stages the client with its notices and checks product metadata. CI artifacts are unsigned test builds, not public updates. Signing scope is limited to TT+.exe and TTPlusActivation.exe built from reviewed project sources, subject to eligibility of this fork. No upstream or third-party binaries are submitted for signing.

The release approver must check the upstream release provenance, review all changes relative to the upstream baseline, enforce the TT+ product name and matching version in the signing configuration, verify any resulting Windows signatures and generate checksums from the final package before publication.

## Privacy and support

Read the [privacy policy](PRIVACY.md) and [service terms](https://ttplus.download/terms/) before signing in. The client communicates with Second Life and TT+ services. Device registration, avatar association and optional translation involve network processing. See also [Linden Lab privacy](https://lindenlab.com/privacy). Report security or privacy concerns privately to contact@ttplus.download. Do not send passwords, activation codes or chat transcripts.

To remove the portable build, close the viewer and delete its extracted application folder. This leaves local settings and logs intact. Contact support separately for account data requests.

[Privacy](PRIVACY.md) · [Data flows](DATA-FLOWS.md) · [Security](SECURITY.md)
