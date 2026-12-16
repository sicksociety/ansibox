# Code signing policy

**AnsiBox v2.1.0 is unsigned.** Windows may display an unknown publisher warning or block execution. AnsiBox has no active SignPath Foundation certificate. The project intends to apply for [SignPath Foundation](https://signpath.org/) signing. No application approval or endorsement is implied.

## Release responsibilities

[**@sicksociety**](https://github.com/sicksociety) maintains this repository and currently holds all three roles.

| Role | Responsibility |
| --- | --- |
| Author | Maintain the source code, build scripts and GitHub Actions workflows. |
| Reviewer | Review contributions from other authors before merging, including changes to dependencies and build steps. |
| Approver | Check the release commit, version, workflow results and intended files before approving a release or signing request. |

Before enabling production signing, every team member must use multi-factor authentication for GitHub and the signing service. Each release signing request requires manual approval.

## What we publish

The [Windows workflow](.github/workflows/windows.yml) tests tagged source and builds the Windows executable with the PowerShell engine embedded. It checks the product name and version against Cargo.toml. Release assets come from the tagged repository. QEMU and guest operating system images are obtained separately and are outside the scope of AnsiBox signing.

Only the initial `v2.1.0` tag permits unsigned publication. Later tags require signing to succeed. Development certificates are for local testing. Never install one as a trusted root to run AnsiBox.

## Verify a download

Use the [official releases](https://github.com/sicksociety/ansibox/releases). For v2.1.0, download `ansibox.exe` and `SHA256SUMS` from the same release, then run the following in their directory.

```powershell
$hash = (Get-FileHash -LiteralPath .\ansibox.exe -Algorithm SHA256).Hash
if ((Get-Content -LiteralPath .\SHA256SUMS) -notcontains "$hash  ansibox.exe") {
    throw 'Checksum mismatch. Do not run this file.'
}
```

A matching digest detects a corrupted or mismatched download. Anyone able to replace both files can also replace the checksum. For this unsigned release, decide whether you trust the release source before running the file. If your environment requires a trusted signature, wait for a signed release.

The one-command launcher is reserved for signed releases. It checks the executable's digest, Authenticode signature and publisher thumbprint before launch. A remote PowerShell pipeline executes the launcher itself immediately, so its source must also be trusted.

See the [privacy policy](PRIVACY.md) for local storage, network access and cleanup.
