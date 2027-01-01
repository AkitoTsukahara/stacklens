# StackLens

StackLens is a local-first security dashboard for developers. Its goal is to help you decide what to update first across your Mac and the personal GitHub repositories you choose to connect.

[日本語](README.ja.md) · [Product design (Japanese)](docs/README.md)

> **Early prototype** · The dashboard records macOS, Homebrew formulae, Composer installations and global Composer and npm packages locally. Compare two scans or export a saved inventory as CycloneDX JSON. Sync Composer advisories manually to check each installation offline. Review PHP and Node.js support dates and macOS update candidates. Review ranked findings, record decisions per copy and rescan to verify fixes. Scan selected Composer and npm lockfiles and compare mise, asdf and nvm selectors with observed installations. [Check package versions offline](docs/README.md#パッケージ照合) and compare evidence with optional read-only GitHub SBOM and Dependabot snapshots. No installable release is available.

## What needs an update?

Your project's dependencies may be up to date while the Composer executable on your Mac is several releases behind. You might also have a second copy that your shell never selects. StackLens shows which Composer copy needs attention, where it came from, and how to update it.

| Question | What StackLens will show |
| --- | --- |
| Which tools are installed? | Versions, paths, and installation sources for runtimes, package managers, and global packages. |
| What should I fix first? | Known exploitation, security support deadlines, available fixes, and the evidence behind each recommendation. |
| Which projects are affected? | Local installations and matching dependencies in selected GitHub repositories, with the source of each finding. |
| Did the update work? | A comparison with the previous scan, including checks that failed or could not run. |

## Privacy and control

The design keeps inventory and scan history on your Mac. The local web dashboard uses downloaded advisory data for offline checks. GitHub access is optional and read-only. StackLens suggests updates and leaves installation to you.

A scan can only cover software it recognizes and advisories it has received. The dashboard will show coverage gaps and the last successful data refresh alongside findings.
