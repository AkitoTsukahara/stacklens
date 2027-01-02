# StackLens

StackLensは、開発者が自分のMacと個人のGitHubリポジトリを見渡し、どのソフトウェアから更新するかを判断するためのローカル型セキュリティダッシュボードです。

[使い方ガイド](https://akitotsukahara.github.io/stacklens/docs/) · [製品サイト](https://akitotsukahara.github.io/stacklens/) · [プライバシーポリシー](https://akitotsukahara.github.io/stacklens/privacy.html) · [セキュリティポリシー](https://akitotsukahara.github.io/stacklens/security.html) · [English](README.md) · [プロダクトの設計方針](https://github.com/AkitoTsukahara/stacklens/blob/main/docs/README.md)

ブラウザーの言語が日本語なら、初回から日本語で表示します。画面上部の **日本語** または **English** で切り替えられます。選択はこのブラウザーに保存されます。保存を禁止している場合はページを開いている間だけ有効です。

## v0.1.9 の導入

macOS 15・26 の Intel（x86_64）と Apple Silicon（arm64）で、個人の信頼できる Mac が対象です。Rosetta を使わずターミナルを開き、新しい空のフォルダで実行します。管理者権限や開発ツール、GitHub アカウントは不要です。[公式リリース](https://github.com/AkitoTsukahara/stacklens/releases/tag/v0.1.9) の CPU 別アーカイブを使用してください。GitHub が自動生成する Source code は実行用ではありません。

**署名について**　実行ファイルにはアドホック署名を付けています。Apple の Developer ID 署名・公証はありません。Gatekeeper や端末管理の方針で起動を拒否された場合は、保護機能を解除せず停止してください。[Apple の説明](https://support.apple.com/ja-jp/102445)も参照してください。

### Homebrew で導入する

[専用 Tap の Formula](https://github.com/AkitoTsukahara/homebrew-stacklens/blob/main/Formula/stacklens.rb) を確認し、信頼できる場合に実行します。Homebrew が `trust` に未対応の場合だけ、その行を省きます。v0.1.0〜v0.1.7 から移る場合は先に終了し、`~/Library/Application Support/StackLens` 全体をバックアップします。以前の履歴と鍵は同じ場所から読み込みます。

~~~sh
brew tap akitotsukahara/stacklens
brew trust --formula akitotsukahara/stacklens/stacklens
brew install --formula akitotsukahara/stacklens/stacklens
stacklens --version
stacklens
~~~

[127.0.0.1:8000](http://127.0.0.1:8000/) を開きます。終了は Ctrl+C。次回からは `stacklens` で起動できます。更新は終了・バックアップ後に `brew update` と `brew upgrade stacklens`、本体の削除は `brew uninstall stacklens` です。履歴は保持されます。Tap が不要になったら `brew untap akitotsukahara/stacklens` で解除します。

### アーカイブから直接導入する

~~~sh
arch=$(uname -m)
archive="stacklens-0.1.9-macos-$arch.tar.gz"
base="https://github.com/AkitoTsukahara/stacklens/releases/download/v0.1.9"
curl -fLO --proto '=https' --proto-redir '=https' "$base/$archive" &&
curl -fLO --proto '=https' --proto-redir '=https' "$base/SHA256SUMS" &&
grep -F "  $archive" SHA256SUMS | shasum -a 256 -c -
~~~

対象ファイルの検証が **OK** となった場合に限り進めます。公開ノートの SHA-256 とも照合してください。ハッシュ単独では発行元を確認できません。GitHub CLI がある場合は以下でビルド証明を検証し、ソースコミットが公開ノートと一致することを確認できます。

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

ブラウザーで [127.0.0.1:8000](http://127.0.0.1:8000/) を開きます。終了はターミナルで Ctrl+C を押し、タブを閉じます。次回は展開先で `./stacklens` を実行します。起動できない場合は、CPU、8000 番ポートの空き、二重起動、配布物の検証結果と保存先の権限を確認します。sudo は使いません。

## 初回スキャンとオフラインでの再確認

[初期セットアップガイド](https://akitotsukahara.github.io/stacklens/docs/setup.html)で操作の流れと完了の目印を確認できます。

**更新管理**　「公開データ」の「すべて同期」で一括取得し、失敗した情報源だけを再試行できます。「保留にする」で理由と見直し日を記録すると、その日まで対応件数から外れます。脆弱性の検出結果は残ります。「エージェントに相談」で対象の更新手順を相談する下書きを確認し、非公開の情報を削除してからコピーするか、ChatGPT（Codex）で開きます。自動送信や更新は行いません。

**画面の見方**　トップの「次にすること」で優先順に確認します。Composer は導入先ごと、依存パッケージは管理ツールと環境ごとにまとまります。詳細はサイドメニューから開きます。狭い画面では左上のメニューを使います。「ローカルプロジェクト」では「追加」でフォルダを選び、「このフォルダを登録」で確定します。「パスを手入力」も使えます。更新の待機期間は「設定とプライバシー」にあります。ヘッダーの「使い方」は公開版のガイドです。

端末や登録プロジェクトのスキャン結果は Mac 内に保存されます。StackLens は結果を外部に送信せず、開発者が収集・二次利用することもありません。公開データの同期、任意の GitHub 連携と最新版の照会は通信を伴います。初回スキャン前に **プライバシーポリシー** と **セキュリティポリシー** から両ポリシーの日本語全文をオフラインで確認できます。StackLens 自体の脆弱性は [GitHub の非公開窓口](https://github.com/AkitoTsukahara/stacklens/security/advisories/new) にご報告ください。

1. **この Mac をスキャン** を押します。macOS のメタデータ、標準の Homebrew Cellar、PATH と指定先の Composer PHAR、Composer のホーム、グローバル npm の prefix（nodebrew の標準配置を含む）を読みます。画面を開くだけではスキャンしません。プロジェクトのスクリプト実行や自動更新も行いません。
2. オンラインのときに **公開データ** で Composer のアドバイザリを同期します。更新候補、サポート期限、優先順位の情報は必要なものを個別に同期します。匿名の一括取得では配布元に IP アドレスと選択した情報源が伝わります。スキャンや照合で資産一覧は送りません。特に npm は 200 MB を超えることがあります。
3. 架空の例として、Composer 2.8.1 が 2 箇所にあり、修正版が 2.8.2 とします。手動配置版に判断を記録し、そのコピーだけ自分で更新します。オフラインで再スキャンし、同じパスと情報源の世代で **修正版を確認済み** を確認します。Homebrew 版には上流の検出が残ります。配布元独自の修正は別途確認します。ファイルの消失・読取失敗、情報源の変更、Done への変更だけでは解消を確認できません。
4. **ローカルプロジェクト** でフォルダを選び、範囲を確認して **このフォルダを登録してスキャン** を押します。直下の composer.lock、package-lock.json v2・v3 と mise・asdf・nvm の指定を読み、標準の導入場所と比較します。新規登録時は「サブフォルダのロックファイルもスキャン」がオンで、`scripts/package-lock.json` なども対象になります。範囲を変更するとその場で再スキャンし、次回も設定が残ります。作業ツリーの HEAD は参考情報です。保存した OSV の GHSA の範囲に対し、Composer は数字 3 要素の安定版、npm はプレリリースを含む SemVer で照合します。以前の版から更新した場合はプロジェクトを再スキャンしてください。**製品別の影響範囲** で環境、位置、情報源を確認できます。ロックだけでは導入済みとは限りません。別名・動的指定・Composer のプレリリース・未対応形式は未確認となり得ます。該当なしは確認した範囲内の結果です。同期失敗時は前回成功分を保持し、7日以上経過した場合や時計が戻った場合は古い情報と表示します。

**依存パッケージの脆弱性** は登録中のローカルプロジェクトとグローバル環境を対象に、エコシステム・パッケージ名・GHSA ごとに 1 件と数えます。重大度で絞り込み、行を開いて影響先と現在の版、上流の修正版を確認できます。重大度不明と照合未確認は別に表示します。GitHub の履歴は **製品別の影響範囲** で確認します。旧版から更新後は **公開データ** で利用する npm または Packagist を手動で再同期してください。EPSS と CISA KEV も個別に同期します。

**パッケージ照合** はグローバル環境と登録中のプロジェクトを表示します。解除済みの記録も確認するには **無効なプロジェクトも含める** を選びます。検索結果は 200 件ずつ移動できます。ロックの読み取り失敗と、範囲を評価できなかったアドバイザリも確認してください。

**検出内容を見る** または **対応を確認** から、導入先ごとに状態・理由・見直し期限を記録できます。**パッケージの対応判断** の履歴はこの Mac に残り、「対応済み」に変更しても検出は消えません。理由に秘密情報を入力しないでください。

対応判断の保存が拒否されると、そのページに下書きが残ります。再読み込み前に必要なメモを控えて、最新の検出内容を確認してください。

### 更新の待機期間（cooldown）

通常の更新候補は公開から既定で 7 日間、優先表示を待ちます。**更新の待機期間（cooldown）** で 0〜30 日に変更できます。0 日で待機を無効にします。セキュリティ修正は既定ですぐに警告します。配布元と互換性を確認したうえで、待機期間を待たずに更新することを推奨します。[対象と例外](https://akitotsukahara.github.io/stacklens/docs/cooldown.html)

## GitHub 連携（任意）

「未完了の Issue」「依存パッケージ」「Dependabot アラート」から必要な項目だけを選びます。対象リポジトリに限定した短期間の fine-grained PAT に[必要な読み取り権限](https://akitotsukahara.github.io/stacklens/docs/github.html#permissions)を付けてください。「一覧を取得」で対象を最大 100 件まで選び、「登録して同期」を押します。再取得は「同期・リポジトリを追加」から行います。トークンは同期ごとに 1 回入力し、StackLens は保存しません。ブラウザーにも保存しないでください。

Issue は PR を除いた未完了分です。番号、題名、起票日時を Mac 内に保存し、初回成功以降は前回成功から新たに起票されたものに「新着」が付きます。本文、投稿者、コメントは保存しません。GitHub が生成する依存パッケージの一覧は、トークンを渡さずに一時 URL からダウンロードします。リポジトリに SBOM ファイルを置く必要はありません。取得失敗時は前回の結果を保持します。「管理」から無効化・リスト削除しても履歴は残ります。トークンの失効は GitHub で行います。

保存済みの公開データでの照合は端末内で行います。任意の最新版照会は初期設定でオフです。許可した場合も選択した名前だけを手動で npm または Packagist に送ります。非公開名を除外してください。[送信先と保存範囲](https://akitotsukahara.github.io/stacklens/privacy.html#registries)

## バックアップ・更新・削除

「設定とプライバシー」→「バックアップを作成」で保存します。終了後は `stacklens backup` でも作成できます。保存先の `~/Library/Application Support/StackLens Backups` には暗号化されていない SQLite とアプリキーが含まれます。共有せず、安全な別のドライブにもコピーしてください。定期保存・自動削除はありません。

終了後に `stacklens backups` で ID を確認し、`stacklens restore ID --confirm` の ID を置き換えて実行します。検証と現在のデータの退避後に復元します。起動後に履歴を確認してください。保存フォルダを失った場合は新しい鍵が生成される前に復元します。自分で保管した信頼できるバックアップだけを使ってください。直接導入した方は展開先の `./stacklens` を使います。[復元手順](https://akitotsukahara.github.io/stacklens/docs/manage.html#backup)

待ち受けはループバック限定ですが、同じ Mac の他のプロセスもアクセスできます。共用端末やポート転送は避けてください。`~/Library/Application Support/StackLens` に鍵を含む .env と、パス・判断・同期情報・リポジトリ履歴を含む storage/stacklens.sqlite を保存します。DB は平文です。プロジェクトや連携先の解除後も記録は残ります。出力した CycloneDX は、非公開パッケージ名の有無を確認してから共有してください。

更新前に終了し、保存フォルダ全体を安全な場所にバックアップします。旧版を残し、新版を検証して別フォルダに展開し、起動後に履歴を確認します。失敗時は終了して更新後のデータを退避し、更新前のバックアップと旧版の組み合わせに戻します。鍵だけを作り直さないでください。アンインストールは終了して展開先を削除します。履歴も消す場合は保存フォルダと出力ファイル、不要なバックアップも削除します。[問い合わせ先](https://github.com/AkitoTsukahara/stacklens/issues)にトークン、実パス、DB の内容を投稿しないでください。

## どれから更新すればいい？

プロジェクトの依存パッケージをすべて更新しても、Mac上のComposer本体は古いままかもしれません。普段のシェルでは選ばれない別のコピーが残っていることもあります。StackLensでは、どのコピーに対応が必要か、どこから導入したか、どう更新できるかを確認できます。

| 知りたいこと | 表示する情報 |
| --- | --- |
| 何が入っている？ | ランタイム、パッケージマネージャー、グローバルパッケージのバージョン、パス、導入元 |
| 何から対処する？ | 悪用の確認状況、セキュリティサポート期限、修正版の有無、優先順位の根拠 |
| どのプロジェクトに影響する？ | Mac上のインストール先と、選択したGitHubリポジトリ内の該当する依存関係、各検出の情報源 |
| 更新で解消した？ | 前回のスキャンとの差分、確認に失敗した項目や未対応の項目 |

## データの扱い

資産情報とスキャン履歴はMac内に保存し、ローカルのWeb画面で確認できます。公開された脆弱性情報を事前に取得すれば、オフラインでも照合できる設計です。GitHub連携は任意で、読み取り専用です。更新方法を提示し、インストールは利用者に委ねます。

検出範囲は識別できたソフトウェアと取得済みの脆弱性情報に限られます。結果には、確認できなかった範囲とデータの最終同期成功日時を併記します。

## ライセンス

StackLens 本体は [MIT ライセンス](LICENSE) で公開しています。第三者の著作物にはそれぞれのライセンスが適用されます。
