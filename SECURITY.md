# Security policy

StackLens is for a single trusted user on a personal Mac. The dashboard listens on loopback, has no login, and stores unencrypted inventory history. Do not expose it through port forwarding or use it on a shared machine.

## Reporting a vulnerability

[Report privately through GitHub](https://github.com/AkitoTsukahara/stacklens/security/advisories/new) for problems in StackLens, its release artifacts or its official Homebrew tap. Please keep sensitive details out of public issues and pull requests.

Include the affected version, installation method, macOS version, CPU, expected and observed behavior, impact and minimal steps using fictional data. Omit tokens, keys, local paths, databases, real inventories and raw logs. Report vulnerabilities in third-party products to their maintainers.

We review reports privately and coordinate remediation and disclosure with the reporter. Fixes target the latest stable release on macOS 15 and 26 for Apple Silicon and Intel. Backports are not guaranteed. Check [advisories](https://github.com/AkitoTsukahara/stacklens/security/advisories) and [release notes](https://github.com/AkitoTsukahara/stacklens/releases) for updates.

## 脆弱性の報告

StackLens 本体・配布物・公式 Tap の問題は [GitHub の非公開報告窓口](https://github.com/AkitoTsukahara/stacklens/security/advisories/new) をご利用ください。公開 Issue に詳細を書かず、秘密情報や実際の資産情報を除いてご報告ください。

[セキュリティポリシー](https://akitotsukahara.github.io/stacklens/security.html) · [プライバシーポリシー](https://akitotsukahara.github.io/stacklens/privacy.html)
