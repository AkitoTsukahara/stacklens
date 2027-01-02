# macOS リリースの方針

[進捗と判定基準](https://github.com/AkitoTsukahara/stacklens/issues/43) · [設計](README.md)

## 対象と検証

ターミナルから手動で起動・終了する個人開発者向け CLI を GitHub Releases で配布する。常駐サービス、インストーラー、管理者権限、開発ツールは不要。ネイティブの CPU ごとに macOS 15 でビルドした同じアーカイブを次の環境で検証する。

| CPU | ビルド・導入・一連の受け入れ | 同じファイルの互換性確認 |
| --- | --- | --- |
| Apple Silicon (arm64) | macOS 15 | macOS 26 |
| Intel (x86_64) | macOS 15 | macOS 26 |

[GitHub ホストランナー](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) でネイティブ CPU と OS を記録する。クリーンな一時 HOME とシステムツール限定の PATH でソース外に展開。各組み合わせで初回起動、2 回のスキャン、再起動、オフライン照合、出力、入れ替えと削除を検証する。対応は検証したメジャー OS に限る。Rosetta、他 OS、他の CPU、全機種での動作、ブラウザーでダウンロードした GUI アプリとしての起動は対象外。

## 配布単位

Web の Cargo.toml の SemVer を採用し、初回は v0.1.0、Homebrew 対応は v0.1.1。タグは検証した main のコミットに固定する。成果物は CPU 別の stacklens-VERSION-macos-ARCH.tar.gz、SHA256SUMS とリリースノート。アーカイブには起動スクリプト、実行ファイル、ビルド済み静的ファイル、テンプレート、版・コミット、第三者のライセンスと利用手順を含める。DB スキーマはバイナリに埋め込む。自動生成のソース ZIP は実行用ではない。

起動は展開先の ./stacklens、終了は Ctrl+C。初回に ~/Library/Application Support/StackLens に専用設定、ランダムな鍵と SQLite 保存先を作る。更新時は終了後にこのディレクトリを別途バックアップし、別の新しい展開先から起動する。障害時は旧版と更新前バックアップの組で戻す。展開先のみの削除では履歴を保持。完全削除では保存先と別途出力したファイルも削除する。

## 信頼と公開可否

- [Apple の配布要件](https://developer.apple.com/developer-id/) と [Gatekeeper](https://support.apple.com/en-us/102445) を確認した。ビルド機に有効な Developer ID 署名用 ID はない。今回はアドホック署名でバイナリの整合性を確認する。発行者の身元を Apple が保証する署名・公証はない。Gatekeeper や組織のポリシーにより起動を拒否される場合は停止する。保護機能の解除は求めない。
- Developer ID 署名・公証を行う場合は [Apple Developer Program](https://developer.apple.com/programs/enroll/)（通常年額 99 米ドル相当、地域差あり）、Developer ID Application 証明書と秘密鍵、公証用資格情報が必要。今回は購入・登録・秘密鍵の持ち出しを行わない。公開リポジトリの GitHub Actions で短期 OIDC と [ビルド証明](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) を使う。公開にはリポジトリへの書き込み権限が必要。利用者の GitHub 認証は任意の連携時のみ。
- リリース担当者はチェックサムに加え gh attestation verify でリポジトリ、ワークフロー、ソースコミットを確認する。ハッシュだけでは配布元を証明できない。公開後にも再取得して同じ検査と起動を行う。
- CI、依存監査と利用条件、情報漏えい対策、全対象の受け入れ、署名・ビルド証明、版・コミット・ハッシュのどれかが未確認、または公開を妨げる問題があれば公開しない。修正は再ビルドし全対象で再検証。公開後の重大な問題は公開を取り下げ、影響と復旧方法を Issue に告知し、新しい版で再配布する。公開済みタグや添付ファイルを同名で上書きしない。

## ビルドと起動確認

macOS 15 の各ネイティブ環境で Rust stable（rust-docs を含む）、Xcode Command Line Tools、Node.js 24 と npm を用意する。開発用の .env や DB を含めないよう、[ビルド](../scripts/release/build.sh) は HEAD の git archive を一時ディレクトリに展開する。Cargo と npm のロックファイルを使い、ファイルパスを置換し、必要なファイルのみを別ディレクトリに収集する。

```sh
scripts/release/build.sh
scripts/release/smoke.sh "dist/stacklens-$(node scripts/release/metadata.mjs version)-macos-$(uname -m).tar.gz" "$(git rev-parse HEAD)"
```

[起動スクリプト](../scripts/release/stacklens) はシステムツールを絶対パスで実行する。起動のたびにサーバーの署名整合性を確認する。保存ディレクトリのファイル記述子を lockf で排他ロックして二重起動を拒否し、終了直後の再起動を許可する。設定は初回生成の鍵に限定し、Laravel のデバッグ・テレメトリー・外部向け待ち受け設定を呼び出し元から引き継がない。初回スキャンなどの保存操作で組み込みスキーマを適用する。

[配布検証](../.github/workflows/release.yml) は main の承認済みの版で手動実行する。ビルドジョブは読み取り専用、証明ジョブはビルド済み成果物だけを読み込む。成果物は 14 日以内に保存する。再ビルドで同一ハッシュになるとは限らないので、公開用に再ビルドしない。リリースノートに対象コミットと実行 URL を記載する。

## 配布時の保護と受け入れ

クリーンな Mac で 8000 番が空いていることを確認し、リポジトリ直下で以下を実行する。Node.js は試験の制御にのみ使う。サーバーは一時 HOME を使い、開発ツールを除いた PATH で起動する。

```sh
node scripts/release/accept.mjs "dist/stacklens-$(node scripts/release/metadata.mjs version)-macos-$(uname -m).tar.gz"
```

| 境界 | 確認内容 |
| --- | --- |
| ローカル HTTP | 実プロセスの TCP 待ち受けが 127.0.0.1:8000 のみ。外部 Host・Origin からの閲覧と出力、全 POST の不正なトークンを拒否。DB は空のまま。キャッシュ、フレーム表示、参照元の送信を抑止。 |
| 収集と照合 | 試験サーバーの外向き IP 接続を sandbox-exec で拒否。手動 PHAR を一時ファイルから収集、Homebrew 版は保存境界に投入。固定の公開情報で 2 件から手動版だけを修正版に替え、再スキャンで 1 件、破損時に未確認となることを検証。Cellar 収集自体は Infra の receipt テストで検証。 |
| 同期と GitHub | [公開フィード](../crates/infra/src/feeds.rs)は固定 URL と認証のない GET。端末のパス・一覧は送らない。[GitHub](../crates/infra/src/github/data.rs) は選択対象の GET と検証済みの次ページカーソルのみ。フェイクで再送、権限不足、失効、ページ途中失敗を確認。配布試験では保存済み SPDX とアラート・権限エラーを投入し、解除後の取得を拒否。本人のトークンは使わない。テレメトリーなし。 |
| 保存と削除 | ディレクトリは 0700、設定・鍵・DB は 0600。実ファイルのモードを確認。ダミー秘密値と鍵が DB・ログ・画面・エラー・CycloneDX に出ないこと、不要なパスがログ・エラー・出力に出ないことを確認する。別パスへの同版再導入、鍵・判断・履歴の保持、本体のみ削除、保存先削除まで実行。 |

**残るリスク**　同じ Mac の別プロセスからのアクセスはローカル HTTP の信頼境界内。マルチユーザー機やポート転送は対象外。DB は平文で、鍵での暗号化は行わない。手動で書き出す SBOM には機密のパッケージ名が入り得る。テストのネットワーク制限は試験用であり、通常起動時の OS サンドボックスではない。GitHub 本番の権限設定や将来の応答変更、過去の配布版からの移行は未検証。上記を利用条件に明示し、結果・ハッシュ・実行環境と公開判断を [#41](https://github.com/AkitoTsukahara/stacklens/issues/41) と [#42](https://github.com/AkitoTsukahara/stacklens/issues/42) に残す。

## v0.1.1 以降の公開

配布の操作は管理者の端末で開始する。GitHub Actions にはソースと証明を扱う権限だけを与える。ビルドや PR に別リポジトリを書き換えられる資格情報を渡さない。[専用 Tap](https://github.com/AkitoTsukahara/homebrew-stacklens) の CLI Formula は両 CPU の SHA-256 と URL を持ち、同梱一式を libexec に配置する。配布物の隔離属性や端末の保護設定は変更しない。

1. web/Cargo.toml の安定版、web/Cargo.lock、日英 README と docs/releases/vX.Y.Z.md を PR で準備し、[依存監査](README.md#開発環境) と利用条件の確認結果を記録する。main の CI が通ったら、Node.js 24.2 以降、両リポジトリを更新できる gh、git のあるクリーンな main で実行する。下は今回の例。

~~~sh
node --test scripts/release/*.test.mjs
node scripts/release/ship.mjs --publish v0.1.6
~~~

2. [公開スクリプト](../scripts/release/ship.mjs) が main の SHA と CI を確認し、[Actions](../.github/workflows/release.yml) で両 CPU をビルドする。4 環境で同じファイルを直接展開し、さらに一時 Tap のローカル URL で brew install、起動と削除、データ保持を検証する。Homebrew 試験は使い捨ての環境に限る。
3. 同じ SHA の全ジョブと証明が成功した場合に限り、取得した両ファイルのビルド証明を検証して SHA256SUMS を生成する。下書きの添付を 1 件ずつ検証して公開する。タグと公開先からの再取得結果を確認後、専用 Tap の Formula を更新し、実際の公開 URL と Tap を使って同じ 4 環境で再試験する。
4. 公開前の中断時には表示された候補の run ID を控える。ランナー不足は当該 run の失敗ジョブを再実行する。成功した候補から再開する場合は同じコマンドの末尾にその ID を渡す。既存の下書きは同じ SHA、本文とハッシュに限り不足ファイルだけを補う。公開後の Tap 更新失敗も同じ候補から再開できる。公開後の検証だけなら gh workflow run release.yml --ref main -f published=true を使う。main の移動や別内容のタグ、資産の相違、Tap の巻き戻しは自動で上書きしない。重大な問題では Tap の配布も停止し、上記の取り下げ手順に従う。

旧版からの移行は、両版の配布物を確認した後に node scripts/release/accept.mjs 新版のアーカイブ 旧版のアーカイブ で試験できる。一時 HOME の初期データを旧版で作成し、新版の起動後に鍵・履歴・判断と再照合を検証する。

## 製品サイト

[GitHub Pages](https://akitotsukahara.github.io/stacklens/) は公開中の最新版だけを案内する。トップと画像は site/、ガイド本文は [docs/guide](guide/) に置く。[生成処理](../scripts/build-site.mjs) で共通の目次、前後のページ、ローカル検索、web/Cargo.toml の版を組み込む。本文に版を埋め込むには `{{version}}` を使う。プレビュー用の空ディレクトリを作り、`node scripts/build-site.mjs <出力先>` で生成する。検証には `node --test scripts/site.test.mjs` を使う。

[Pages ワークフロー](../.github/workflows/pages.yml) が GitHub Releases の最新タグとマニフェストの一致を確認する。次版の準備中は現行サイトを維持する。配布検証後に ship.mjs が Pages を再実行する。再実行だけなら `gh workflow run pages.yml --ref main` を使う。公開後はトップと [使い方](https://akitotsukahara.github.io/stacklens/docs/) の版と導入例を確認する。
