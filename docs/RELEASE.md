# 初回リリースの方針

[進捗と判定基準](https://github.com/AkitoTsukahara/stacklens/issues/43) · [設計](README.md)

## 対象と検証

ターミナルから手動で起動・終了する個人開発者向け CLI を GitHub Releases で配布する。常駐サービス、インストーラー、管理者権限、開発ツールは不要。ネイティブの CPU ごとに macOS 15 でビルドした同じアーカイブを次の環境で検証する。

| CPU | ビルド・導入・一連の受け入れ | 同じファイルの互換性確認 |
| --- | --- | --- |
| Apple Silicon (arm64) | macOS 15 | macOS 26 |
| Intel (x86_64) | macOS 15 | macOS 26 |

[GitHub ホストランナー](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) でネイティブ CPU と OS を記録する。クリーンな一時 HOME とシステムツール限定の PATH でソース外に展開。各組み合わせで初回起動、2 回のスキャン、再起動、オフライン照合、出力、入れ替えと削除を検証する。対応は検証したメジャー OS に限る。Rosetta、他 OS、他の CPU、全機種での動作、ブラウザーでダウンロードした GUI アプリとしての起動は対象外。

## 配布単位

Web の Cargo.toml の SemVer を採用し、初回は v0.1.0。タグは検証した main のコミットに固定する。成果物は CPU 別の stacklens-VERSION-macos-ARCH.tar.gz、SHA256SUMS とリリースノート。アーカイブには起動スクリプト、実行ファイル、ビルド済み静的ファイル、テンプレート、版・コミット、第三者のライセンスと利用手順を含める。DB スキーマはバイナリに埋め込む。自動生成のソース ZIP は実行用ではない。

起動は展開先の ./stacklens、終了は Ctrl+C。初回に ~/Library/Application Support/StackLens に専用設定、ランダムな鍵と SQLite 保存先を作る。更新時は終了後にこのディレクトリを別途バックアップし、別の新しい展開先から起動する。障害時は旧版と更新前バックアップの組で戻す。展開先のみの削除では履歴を保持。完全削除では保存先と別途出力したファイルも削除する。

## 信頼と公開可否

- [Apple の配布要件](https://developer.apple.com/developer-id/) と [Gatekeeper](https://support.apple.com/en-us/102445) を確認した。ビルド機に有効な Developer ID 署名用 ID はない。今回はアドホック署名でバイナリの整合性を確認する。発行者の身元を Apple が保証する署名・公証はない。Gatekeeper や組織のポリシーにより起動を拒否される場合は停止する。保護機能の解除は求めない。
- Developer ID 署名・公証を行う場合は [Apple Developer Program](https://developer.apple.com/programs/enroll/)（通常年額 99 米ドル相当、地域差あり）、Developer ID Application 証明書と秘密鍵、公証用資格情報が必要。今回は購入・登録・秘密鍵の持ち出しを行わない。公開リポジトリの GitHub Actions で短期 OIDC と [ビルド証明](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) を使う。公開にはリポジトリへの書き込み権限が必要。利用者の GitHub 認証は任意の連携時のみ。
- リリース担当者はチェックサムに加え gh attestation verify でリポジトリ、ワークフロー、ソースコミットを確認する。ハッシュだけでは配布元を証明できない。公開後にも再取得して同じ検査と起動を行う。
- CI、依存監査と利用条件、情報漏えい対策、全対象の受け入れ、署名・ビルド証明、版・コミット・ハッシュのどれかが未確認、または公開を妨げる問題があれば公開しない。修正は再ビルドし全対象で再検証。公開後の重大な問題は公開を取り下げ、影響と復旧方法を Issue に告知し、新しい版で再配布する。公開済みタグや添付ファイルを同名で上書きしない。
