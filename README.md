# StackLens

StackLens is a local-first security dashboard for developers. Its goal is to help you decide what to update first across your Mac and the personal GitHub repositories you choose to connect.

[User guide (Japanese)](https://akitotsukahara.github.io/stacklens/docs/) · [Website (Japanese)](https://akitotsukahara.github.io/stacklens/) · [Privacy policy (Japanese)](https://akitotsukahara.github.io/stacklens/privacy.html) · [Security policy](https://github.com/AkitoTsukahara/stacklens/security/policy) · [日本語](README.ja.md) · [Product design (Japanese)](https://github.com/AkitoTsukahara/stacklens/blob/main/docs/README.md)

StackLens starts in Japanese for Japanese browsers and English otherwise. Select **日本語** or **English** in the header. The preference stays in this browser, or on the current page if storage is blocked.

## Install v0.1.9

For a single trusted user on macOS 15 or 26, Intel (x86_64) or Apple Silicon (arm64). Open Terminal in native mode, outside Rosetta. No administrator account, developer tools, GitHub account or background service required. Use a new, empty folder and the [official release](https://github.com/AkitoTsukahara/stacklens/releases/tag/v0.1.9). Use the CPU archive, not GitHub's automatic source download.

**Trust and availability.** The binary has an ad hoc signature. There is no Apple Developer ID signature or notarization. Gatekeeper or device policy may prevent startup. If blocked, stop and keep security protections enabled. See [Apple's guidance](https://support.apple.com/en-us/102445).

### Homebrew

Review the [tap formula](https://github.com/AkitoTsukahara/homebrew-stacklens/blob/main/Formula/stacklens.rb) before trusting it. Skip the trust line only if your Homebrew lacks that command. When upgrading from v0.1.0 through v0.1.7, stop the old server and back up all of `~/Library/Application Support/StackLens` first. Both methods share the same key and history.

~~~sh
brew tap akitotsukahara/stacklens
brew trust --formula akitotsukahara/stacklens/stacklens
brew install --formula akitotsukahara/stacklens/stacklens
stacklens --version
stacklens
~~~

Open [127.0.0.1:8000](http://127.0.0.1:8000/). Stop with Ctrl+C. Next time run `stacklens`. Stop and back up before `brew update` and `brew upgrade stacklens`. Use `brew uninstall stacklens` to remove the program while keeping data. Remove the tap with `brew untap akitotsukahara/stacklens`.

### Direct archive

~~~sh
arch=$(uname -m)
archive="stacklens-0.1.9-macos-$arch.tar.gz"
base="https://github.com/AkitoTsukahara/stacklens/releases/download/v0.1.9"
curl -fLO --proto '=https' --proto-redir '=https' "$base/$archive" &&
curl -fLO --proto '=https' --proto-redir '=https' "$base/SHA256SUMS" &&
grep -F "  $archive" SHA256SUMS | shasum -a 256 -c -
~~~

Proceed only if the selected archive reports **OK**. Compare its SHA-256 with the release notes. The checksum alone cannot establish authorship. If you have GitHub CLI, verify the build attestation and check that the source commit matches the release notes.

~~~sh
gh attestation verify "$archive" --repo AkitoTsukahara/stacklens \
  --signer-workflow AkitoTsukahara/stacklens/.github/workflows/release.yml
~~~

~~~sh
tar -xzf "$archive" &&
cd "stacklens-0.1.9-macos-$arch" &&
./stacklens --version &&
./stacklens
~~~

Open [127.0.0.1:8000](http://127.0.0.1:8000/) in your browser. Stop with Ctrl+C and close the tab. Next time run `./stacklens` inside the extracted folder. If startup fails, check the CPU, free port 8000, stop other instances and verify the archive and data permissions. Never run it with sudo.

## Try an offline recheck

Device and project scans stay on your Mac. StackLens does not upload scan results, and the developer does not collect or reuse them. Manual feed sync, optional GitHub sync and opt-in package name lookups contact external services. [Initial setup guide (Japanese)](https://akitotsukahara.github.io/stacklens/docs/setup.html). Read **Privacy policy** and **Security policy** offline in Japanese before your first scan. [Report vulnerabilities in StackLens privately](https://github.com/AkitoTsukahara/stacklens/security/advisories/new).

1. Select **Scan this Mac** to record local inventory. The browser only shows saved data until you scan. The scan reads macOS metadata, standard Homebrew Cellars, Composer PHARs on PATH and configured paths, Composer homes and global npm prefixes including standard nodebrew versions. It does not install updates or execute project scripts.
2. In **Public data**, sync Composer advisories while online. Pick other feeds separately for updates, runtime support or prioritization. Anonymous requests expose your IP and the requested feed to its publisher. Scanning and matching send no inventory. Entire feeds can be large, especially npm (over 200 MB).
3. Example with fictitious versions. Suppose two copies of Composer 2.8.1 match an advisory fixed in 2.8.2. Record a decision for the manual copy, update only that copy yourself, disconnect and scan again. Check the same path and feed generation for **Fixed version verified**. The Homebrew copy can still match upstream. Distribution patches require separate confirmation. A missing or unreadable file, changed feed or a decision marked Done cannot prove a fix.
4. In **Local projects** select a folder, review the scope, then **Register and scan this folder**. StackLens reads composer.lock and package-lock.json v2/v3, mise, asdf and nvm selectors at its root. New folders include nested lockfiles such as `scripts/package-lock.json` by default. Changing **Scan lockfiles in subfolders** rescans only that project and remembers the setting. It checks default installation locations. HEAD is only context for a working tree. Compare stable three-part Composer versions and npm SemVer versions (including prereleases) against saved OSV advisories. Rescan older projects to recover prerelease versions. See **Impact by product** for each environment, location and source. Locks do not prove installation. Aliases, dynamic selectors, Composer prereleases and unsupported formats can remain unverified. No match is limited to coverage. Check errors and dates. A failed sync keeps the previous data. Feeds aged seven days or affected by clock rollback are marked stale.

**Dependency vulnerabilities** counts one finding per ecosystem, package and GHSA across active local projects and global environments. Filter by severity and expand a row to inspect affected locations, observed versions and upstream fixes. Unknown severity and unverified packages are separate. GitHub snapshots stay in **Impact by product**. After upgrading, manually sync the npm or Packagist feed in **Public data** for severity information. EPSS and CISA KEV use their own saved feeds.

**Package checks** shows global environments and active projects. Choose **Include inactive projects** to see retained history. Page through results in groups of 200 and check for unreadable lockfiles and unverified advisory ranges.

Choose **Inspect finding** or **Review decision** to record a status, reason and review date for this package location. **Package decisions** keeps history on this Mac. Marking a finding Done does not remove the detection. Keep secrets out of notes.

If a decision is rejected, its draft stays on the current page. Copy any notes you need before reloading and review the latest finding.

**Update review** — Use **Sync all** in **Public data** and retry only failed sources. **Put on hold** records a reason and a UTC review date. Held actions stay out of the dashboard count until that date, while findings remain visible. Use **Ask an agent** to review a draft, remove private names, then copy it or open it in ChatGPT (Codex). StackLens never submits the draft or installs updates.

**Navigation** — Start with **What to do next**. Advisories are grouped by Composer installation or by package manager and environment. Open individual sections from the sidebar or the menu on small screens. In **Local projects**, click **Add**, choose a folder and confirm with **Register folder**. Manual entry remains available. Find the cooldown under **Settings and privacy**. The header links to the guide for the published release.

### Update cooldown

The dashboard defers routine update prompts for 7 days by default. Open **Update cooldown** to choose 0–30 days and whether to alert immediately for security fixes (on by default). Review security fixes promptly and apply verified fixes without waiting for the cooldown. When publication dates are unavailable the app cannot calculate a deadline. Findings remain visible. StackLens does not install updates.

## Optional GitHub access

In GitHub, select **Open issues**, **Dependencies** or **Dependabot alerts** independently. Use a short-lived fine-grained token for selected repositories with read-only Metadata for the list, Issues for issues, Contents for private dependencies and Dependabot alerts for alerts. Decline password saving. Select **Fetch list** and **Register and sync** for up to 100 repositories. Open **Sync or add repositories** for subsequent manual syncs. A retry requires a fresh token entry. StackLens never stores the token.

GitHub generates the list from its dependency graph. No SBOM file is required. Only api.github.com receives your token. A time-limited download from dgpproduction.blob.core.windows.net is fetched without this token. The first successful open issue list establishes a baseline. Later syncs highlight new filings. Pull requests, bodies, authors and comments are excluded. Numbers, titles and dates are stored locally in plain text. Failed syncs keep previous results. Disabling or removing a repository from the list retains local history. Revoke tokens in GitHub settings.

Package checks use saved advisories locally. Optional version checks are off by default. With permission, only selected names are sent to npm or Packagist for a manual lookup. Exclude private names before sending. [Data handling](https://akitotsukahara.github.io/stacklens/privacy.html#registries)

## Backup, upgrade and remove

Use **Settings and privacy → Create backup**. After stopping with Ctrl+C you can also run `stacklens backup`. Keep a private copy of `~/Library/Application Support/StackLens Backups` on another drive. Each snapshot includes the unencrypted SQLite database and application key. There is no automatic rotation.

With the server stopped, use `stacklens backups` to list IDs, then `stacklens restore ID --confirm` to replace current data. Restore checks the snapshot and saves a safety copy first. Restart and check history. If the entire data folder was lost, restore before starting the app to avoid generating a different key. Only use your own trusted snapshots. For archive installs, use `./stacklens` in the extracted folder.

The server listens on loopback. Other processes on this Mac can access it. Avoid shared machines and port forwarding. Private files under `~/Library/Application Support/StackLens` include the key in .env and unencrypted storage/stacklens.sqlite with paths, decisions, feeds and repository history. The key does not encrypt the database. Removing a project or disabling a repository retains its data. Review exported CycloneDX files for private package names before sharing.

Before upgrading, stop StackLens and back up the entire `~/Library/Application Support/StackLens` folder securely. Keep the old application. Verify and extract an update in a separate folder, start it and check history. If it fails, stop it, move the new data aside and restore the matching backup and previous application together. Do not replace the key alone. To uninstall, stop and delete the application folder. To erase history, also delete the StackLens data folder, exported files and any backups you no longer need. See [support and issues](https://github.com/AkitoTsukahara/stacklens/issues). Do not post tokens, private paths or database contents.

## What needs an update?

Your project's dependencies may be up to date while the Composer executable on your Mac is several releases behind. You might also have a second copy that your shell never selects. StackLens shows which Composer copy needs attention, where it came from, and how to update it.

| Question | What StackLens shows |
| --- | --- |
| Which tools are installed? | Versions, paths, and installation sources for runtimes, package managers, and global packages. |
| What should I fix first? | Known exploitation, security support deadlines, available fixes, and the evidence behind each recommendation. |
| Which projects are affected? | Local installations and matching dependencies in selected GitHub repositories, with the source of each finding. |
| Did the update work? | A comparison with the previous scan, including checks that failed or could not run. |

## Privacy and control

The design keeps inventory and scan history on your Mac. The local web dashboard uses downloaded advisory data for offline checks. GitHub access is optional and read-only. StackLens suggests updates and leaves installation to you.

A scan can only cover software it recognizes and advisories it has received. The dashboard will show coverage gaps and the last successful data refresh alongside findings.

## License

StackLens is available under the [MIT License](LICENSE). Third-party components retain their own licenses.
