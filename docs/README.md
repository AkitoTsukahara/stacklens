# StackLens 設計方針

[English overview](../README.md) · [日本語の概要](../README.ja.md)

[開発ロードマップと完了条件](ROADMAP.md) · [実装・テストの指針](../AGENTS.md)

StackLensは、個人の開発者が「何を使っているか」「何から更新するか」「更新で解消したか」を自分の端末で確認するためのツールを目指す。macOS、Homebrew、Composer 本体、Composer と npm のグローバル環境を棚卸しし、保存した結果の比較と SBOM 出力ができる。公開情報を手動で同期すると、Composer 本体の脆弱性、ランタイムの期限、macOS の更新候補をオフラインでも確認できる。ローカルプロジェクトと任意の GitHub 連携を含む[ロードマップ](ROADMAP.md)の M5 まで実装した。

初期セットアップでは、端末の読み取り成功と、手動同期した macOS の公開データによる照合を確認する。初期設定の完了後は折り畳み、設定から再表示できる。照合不能や同期失敗、古いデータを完了扱いにしない。プロジェクト・GitHub は任意で、端末だけでも完了する。

## 判断の単位

同じ名前のツールでも、導入元や利用場所によって対応方法が変わる。たとえばComposerの更新を考えるときは、次の対象を分けて記録する。

| 対象 | 識別する情報 | 判断したいこと |
| --- | --- | --- |
| Homebrewで導入したComposer | Formula、バージョン、実体のパス | 配布元に修正版があるか |
| 手動配置したComposer PHAR | ファイルの場所、確認できたバージョン | 別のコピーが残っていないか |
| Composerのグローバルパッケージ | パッケージ名、バージョン、グローバル環境 | どのツールが影響を受けるか |
| リポジトリの依存関係 | リポジトリ、対象リビジョン、ロックファイル、パッケージ | どのプロジェクトで更新が必要か |

シンボリックリンクは実体と対応付ける。現在のPATHで選ばれるもの、プロジェクトで指定されたもの、利用状況が不明なものを区別する。PATHにないことだけで未使用とは判定しない。

## 対象範囲と優先順

1. **端末の棚卸し**　macOSのバージョンとビルド、Homebrew、PHP、Composer、Node.js、npm、Composerとnpmのグローバルパッケージを対象にする。スナップショットを保存し、差分表示とCycloneDX形式のSBOM出力に対応する。
2. **更新と脆弱性の照合**　Composer本体の既知の脆弱性、PHPとNode.jsのサポート期限、macOSの更新候補から始める。通常の更新、脆弱性の修正、サポート終了を別々に表示する。
3. **対応の管理**　優先理由、推奨する更新方法、対応履歴を表示し、再スキャンで結果を確認する。
4. **対象の拡張**　個人のGitHub連携、ローカルプロジェクト、mise・asdf・nvmなどのバージョン管理ツールを扱う。Dockerイメージ、エディター拡張、AI開発ツール、MCPサーバーは追加候補とする。

当面は個人のMacを対象とする。組織管理、マルチテナント、端末への一括配布は扱わない。

## ローカルでの処理と通信

- **収集**　一般ユーザー権限で読み取れるメタデータを優先する。検出した実行ファイルやプロジェクトのスクリプトを無条件に起動しない。
- **同期**　公開データの取得と端末のスキャンを分離する。パッケージ名やバージョンの一覧を外部に送らず、一括取得したデータを使って端末内で照合する。オフライン時は情報源ごとの最終同期成功日時を表示する。
- **保存**　資産、検出根拠、対応履歴をローカルのSQLiteに保存する。テレメトリーは送信しない。SBOMの出力時はローカルパスや認証情報の混入を防ぐ。
- **表示**　Webサーバーはループバックアドレスだけで待ち受け、HostとOriginを検証する。更新コマンドは導入元を確認できた場合に提示し、自動実行しない。

## クリーンアーキテクチャ

Laravel Rust 0.7、Inertia、Svelte 5、TypeScriptを採用する。スキャンの試行はSQLiteに保存する。スキャン処理とWebは同じRustプロセス内で動作する。

次の矢印はコンパイル時の依存方向を表す。

```mermaid
flowchart TD
  Web["Web · Laravel Rust"] --> App["App"]
  Web --> Infra["Infra"]
  Infra --> App
  Infra --> Domain["Domain"]
  App --> Domain
```

| 層 | 実装 | 責務と制約 |
| --- | --- | --- |
| Domain | [stacklens-domain](../crates/domain/src/lib.rs) | [影響範囲](../crates/domain/src/advisory.rs)、[サポート期限](../crates/domain/src/support.rs)、[OS の更新候補](../crates/domain/src/updates.rs)を判定する。外部crateへの依存を持たない。 |
| App | [stacklens-app](../crates/app/src/lib.rs) | [公開データの同期・参照](../crates/app/src/catalog.rs)の手順とポート、取得用の `ReleaseSource` と[履歴の保存・参照](../crates/app/src/history.rs)の契約を定義する。Domainだけに依存する。 |
| Infra | [stacklens-infra](../crates/infra/src/lib.rs) | ポートを実装し、固定パスの `sw_vers` の出力と実行エラーを変換する。[公開データ](../crates/infra/src/feeds.rs)を取得・解析し、[SQLite](../crates/infra/src/sqlite.rs) に試行と成功した世代を保存する。 |
| Web | [stacklens](../web/src/lib.rs) | エントリーポイントで実装を組み合わせる。HTTPの検証、ブロッキング処理の切り離し、Inertiaの表示用データへの変換を担う。 |

Appが必要な操作をtraitで宣言し、実装を外から渡す。新しい保存処理を追加する場合も、Appが必要な読み書きの契約を決め、SQLiteの実装はInfraに置く。Laravelの型やDBの行をDomainに持ち込まない。

### 依存方向を守る仕組み

層ごとにcrateを分けるため、未宣言の依存はコンパイルできない。[依存検査](../scripts/check-layers.mjs)はCargoのメタデータから、開発用・ビルド用・条件付きの依存を含め、許可していない依存の追加を検出する。外部ライブラリを追加するときは許可リストの差分もレビューする。標準ライブラリのI/Oや業務ロジックの置き場所はこの検査の対象外なのでレビューで確認する。

## 開発環境

Rust 1.99以上、rustfmt、Clippy、Node.js 24、npmを使用する。Webを独立したCargoパッケージにしているため、ルートでのテストにLaravelやフロントエンドの取得は不要。

```sh
node scripts/check-layers.mjs
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
```

Domainは正常値と不正値、Appはフェイクを使って成功・対象外・取得失敗を検証する。Infraではコマンド出力の変換と実機での読み取りを検証する。macOS以外では対象外になることを確認する。

### 依存関係の更新

ルートと `web/` の Cargo.lock、`web/package-lock.json` を管理する。CI は PR と main への push で実行し、使用した Rust、Cargo、Node.js、npm の版をログに残す。通常の検証には `--locked` と `npm ci` を使う。依存を変更するときだけ該当するロックファイルを更新し、共有 crate の変更は両方の Cargo プロジェクトで解決を確認する。

依存を更新するときと配布前には以下を確認し、該当する問題、利用条件、対応の判断を PR に記録する。保留の場合は理由と再確認の時期も残す。

- ルートと `web/` で `cargo audit`（要 cargo-audit）を実行し、`web/` では `npm audit` も確認する。これらは開発時に外部の公開情報やレジストリを利用する。
- 直接・推移依存の追加と変更をロックファイルの差分から確認する。Rust は `cargo metadata --locked --format-version 1` の packages、npm は package-lock.json の packages からライセンスを確認し、条件が不明なら配布元の LICENSE を参照する。配布物に必要な表示や同梱物を確認する。

### Webの起動

初回はリポジトリのルートから次を実行する。既存の `.env` とアプリケーションキーは再作成しない。

```sh
cd web
if [ ! -f .env ]; then
  cp .env.example .env
  cargo run --locked -- key:generate
fi
npm ci
npm run check
npm run build
cargo test --locked
cargo run --locked
```

2回目以降は `web/` で `cargo run --locked` を実行し、[ローカル画面](http://127.0.0.1:8000/)を開く。HostとOriginはこのアドレスを前提とする。「Scan this Mac」を押すと OS 情報と対象パッケージの導入情報を読み取り、試行を SQLite に記録する。再読み込みでは保存済みの履歴だけを参照する。取得できなかった場合も直近の成功値と時刻を確認できる。[公開データの同期](#公開データの同期)はスキャンと別に、個別または一括で行う。フロントエンドを変更したら `npm run build` で再生成する。

保存先は `web/.env` の `DATABASE_URL` で指定する。既定値は `sqlite://storage/stacklens.sqlite?mode=rwc` で、相対パスはアプリケーションのベースディレクトリから解決する。初回スキャンまたは同期時にテーブルを作成する。

[Homebrew の収集処理](../crates/infra/src/homebrew.rs) は macOS の `/opt/homebrew` と `/usr/local` にある `Cellar/composer` を調べる。対象は homebrew/core の安定版で、`INSTALL_RECEIPT.json` の版と配置先が一致し、実体を確認できたものに限る。独自の配置は探索しない。非対応の形式や読めない記録は未確認とし、brew・PHP・Composer は起動しない。

[手動配置の PHAR](../crates/infra/src/phar.rs) は起動プロセスの PATH の絶対ディレクトリにある `composer` と `composer.phar` が対象。別の場所は `web/` で `STACKLENS_COMPOSER_PATHS="$HOME/tools/composer.phar" cargo run --locked` のように、起動時の環境変数に絶対ファイルパスを指定する。複数指定はコロンで区切る。明示した場所を先に調べ、最大 256 候補、1 ファイル 16 MiB までとする。差分の確認用に、調べて存在しなかった候補の絶対パスも端末内の SQLite に記録する。読めない場所や壊れたリンクは未確認として別に保存する。

[PHP の PHAR 形式](https://www.php.net/manual/en/phar.fileformat.phar.php)と [Composer のビルド処理](https://github.com/composer/composer/blob/main/src/Composer/Compiler.php) に基づき、アーカイブの別名、CLI、クラスのエントリを確認し、非圧縮のクラス内で版を特定できた場合のみ記録する。ファイルの真正性は保証しない。画面では実体ごとに版、導入元、パスを示す。「Evidence and aliases」で検出根拠と別名を確認できる。「First on PATH」はスキャン時の PATH で最初に見つかった実行ビット付きの候補を示す。シェル固有の設定や利用実績は判定しない。

「Installed packages」では両方の Cellar を走査し、安定版の Formula と同梱ツールを一覧表示する。Composer は専用欄にのみ表示する。公式の PHP、Node.js はバージョン付き Formula も個別に追跡する。[Node.js の Formula](https://github.com/Homebrew/homebrew-core/blob/HEAD/Formula/n/node.rb) に含まれる npm は keg の `libexec/lib/node_modules/npm` または `lib/node_modules/npm` の package.json で名前と版を確認できた場合に表示する。実行中の npm の版を示すものではない。Cask、HEAD 版、独自の Homebrew prefix は対象外。

[Composer のグローバル環境](../crates/infra/src/global/composer.rs) は `COMPOSER_HOME`、`$XDG_CONFIG_HOME/composer`、`~/.composer`、`~/.config/composer` と、`STACKLENS_COMPOSER_HOMES` にコロン区切りで指定した絶対ディレクトリを調べる。各環境の `vendor/composer/installed.json` に記載されたパッケージと依存先が対象。表示するパスは根拠ファイルを指す。独自の vendor ディレクトリや認証設定は読まず、Composer やプラグインは実行しない。環境を読み切れない場合はパッケージの消失を断定しない。

[npm のグローバルパッケージ](../crates/infra/src/global/npm.rs) は [prefix 直下の配置規則](https://docs.npmjs.com/cli/v11/configuring-npm/folders/) に従い、`/opt/homebrew`、`/usr/local`、`NPM_CONFIG_PREFIX`、`npm_config_prefix` と `STACKLENS_NPM_PREFIXES`（コロン区切りの絶対ディレクトリ）を対象とする。`lib/node_modules` 直下とスコープ直下の package.json を読み、npm 本体、入れ子の依存先、.npmrc は収集しない。リンク先のパッケージは未確認とし、スクリプトは起動しない。Composer と npm はそれぞれ最大 64 環境を調べ、環境ごとに Composer は 8,192 パッケージ、npm はスコープを含む 4,096 エントリまでとする。

「Package changes」は直近 2 回を比較する。「From」と「To」で保存順に 2 件を選んで「Compare」を押すと、上の最新の棚卸しを維持したまま比較対象だけが変わる。「To」は「From」より新しい履歴だけを選べる。無効な履歴の組を指定した場合も比較欄で選び直せる。初回は比較対象がないと表示する。

[差分の判定](../crates/domain/src/diff.rs)では Homebrew はインストール先と Formula、製品名の組、手動配置は実体の絶対パスを使う。別名や PATH 優先順だけの変更は数えない。手動配置の追加・消失を示すには、もう一方のスキャンでその実体パスの不在を確認した記録が必要。古い記録に不在情報がない場合、複数版で対応が曖昧な場合や収集できなかった範囲は未確認とする。変更が 0 件でも未確認の範囲が残ることがある。脆弱性の解消は判定しない。

### SBOM の出力

「端末のソフトウェア一覧を出力（SBOM）」の「Saved scan」で 1 回分の記録を選び、「Download JSON」を押す。`GET /sbom?scan=<ID>` は指定した時点のローカル DB だけを読み、[CycloneDX 1.6 JSON](https://cyclonedx.org/docs/1.6/json/) を `stacklens-device-scan-<ID>.cdx.json` として返す。対象はその端末スキャンに限り、別途収集したローカルプロジェクトや GitHub の結果は含まない。再スキャンや外部への送信は行わない。存在しない ID と、記録はあるが確認できた資産が 0 件の状態を区別する。後者は空の components 配列になる。

[App の出力項目](../crates/app/src/export.rs)は製品種別、名前、確認できた版に限定する。[Web の変換](../web/src/sbom.rs)で各実体にファイル内の連番を割り当てる。同じ版の別コピーも別々に残す。識別可能な製品は [Homebrew](https://github.com/package-url/purl-spec/blob/main/types/brew-definition.json)、[Composer](https://github.com/package-url/purl-spec/blob/main/types/composer-definition.json)、[npm](https://github.com/package-url/purl-spec/blob/main/types/npm-definition.json) などの PURL を付ける。外部 tap の所有者やパスを出力せず、版が不明な場合や開発ブランチ名の場合は version を省略する。パッケージ名には非公開の組織名が含まれる可能性があるため、共有前に内容を確認する。未確認の場所は画面で確認する。

### HTTP の検証

[公式スキーマと参照先](../web/tests/cyclonedx-1.6/README.md)はテスト用に固定し、[ダウンロード結果](../web/tests/sbom.mjs)を Ajv でオフライン検証する。パスや認証情報の混入、Host・Origin の拒否、DB の変更がないことも検査する。

HTTP の回帰テストは `web/` で `npm run build`、`cargo build --locked`、`node --test tests/dashboard.mjs` の順に実行する。専用の一時ディレクトリとポートでサーバーを起動し、リクエストの拒否、保存、再起動、障害時の表示用データを確認する。Chrome がある環境では、ビルド後に `node --test tests/browser.mjs` で固定データを使った画面の回帰テストを行う。サイドメニューと Review details は表示中の情報だけを使い、スキャンや同期を行わない。

## 個人のGitHub連携

`POST /github/repositories` は一覧取得時に限り、入力された一時トークンで GitHub の [GET /user/repos](https://docs.github.com/en/rest/repos/repos#list-repositories-for-the-authenticated-user) を参照する。検証した名前、非公開・アーカイブ・Issue 機能の状態、次ページの有無だけを返す。ページ番号から固定ホストの URL を組み立て、応答内のリンクには接続しない。一覧は Inertia の履歴や SQLite に入れず、`POST /github` の select_many で選択した名前だけをトランザクションで登録する。

「一覧を取得」から最大 100 件を選び「登録して同期」を押す。登録済みの対象は一覧を取得せず「選択したリポジトリを同期」で更新できる。初期選択は未完了の Issue。依存パッケージと Dependabot アラートも独立に取得できる。`POST /github/sync` は有効な対象の ID と情報源を 1 組ずつ受け取り、個別のアクセス確認は行わない。認証・通信・保存の失敗で後続を停止し、権限不足や機能無効は情報源ごとに報告して続行する。中止しても送信済みのリクエストは完了することがある。

[権限と解除方法](#github-の権限と解除)を確認する。初期設定では無効とし、GitHubアカウントがなくても端末のスキャンを利用できるようにする。利用者が選んだリポジトリに限り、必要最小限の読み取り権限で依存関係、SBOM、Dependabotアラートを取得する。取得結果は端末内に保存し、ローカルの資産情報をGitHubへ送信しない。

リポジトリの依存関係と端末で確認した実体は別々に保持する。同じアドバイザリから影響先を横断して参照できるようにし、取得日時と対象リビジョンを表示する。権限不足や機能の無効化で取得できない場合は未確認とする。IssueやPRの作成、アラートの変更は行わない。

## Composer 本体の照合

[Composer 公式の GHSA-9hpw-685q-356f](https://github.com/composer/composer/security/advisories/GHSA-9hpw-685q-356f) と [Composer の版の規則](https://getcomposer.org/doc/articles/versions.md) を基に、Composer エコシステムの `composer/composer` の安定版を数値で比較する。開始を含み上限を含まない区間を系列別に保持し、例では 2.9.6 から 2.11.4 未満が該当する。グローバル依存や別の Formula は対象外。手動配置は上流版に基づく判定とし、実際の利用条件やファイルの真正性は確認しない。Homebrew 版が範囲内でも個別の修正状況が不明なら判定不能とする。配布元の修正を示す情報の自動取得は未対応。

## 公開データの同期

「Public data」で情報源ごとに「Sync」を押すか、「Sync all」で一覧の順に取得する。一括同期は個別の同期と同じ経路を利用し、取得や保存の失敗を記録して次に進む。ローカルサーバーとの通信が中断した場合は停止する。「Stop after this source」で処理中の情報源の完了後に停止できる。閲覧とスキャンは通信せず、最新スキャンと各情報源の最後に成功した世代を照合する。同期開始時刻を成功した世代の時刻として記録し、7 日以上経過した場合や時計が巻き戻った場合は古い情報として表示する。未同期、初回失敗、前回成功分の利用を区別する。正常な同期操作を実際の公開元と検証する場合は Web のビルド後に `web/` で `STACKLENS_LIVE_FEEDS=1 node --test tests/dashboard.mjs` を実行する。一時 DB を使い、実機スキャンは行わない。

- Composer 本体は [GitHub のリポジトリ別公開アドバイザリ API](https://docs.github.com/en/rest/security-advisories/repository-advisories#list-repository-security-advisories) から `composer/composer` の公開分を匿名で一括取得する。[GitHub API の利用条件](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service#h-api-terms) とレート制限に従う。公開元の更新を手動同期時に取り込む。網羅性や掲載までの時間は保証しない。
- 取り下げを除き、同じ GHSA の重複をまとめる。内容の衝突、解釈できない範囲、有効な対象がゼロ、続きがあり得る 100 件以上の応答は同期失敗とする。修正版が明記されていなければ不明とする。
- 固定 URL に対し `/usr/bin/curl` で HTTPS GET を行う。設定ファイル・環境変数・認証・自動転送を使わず、[パッケージ照合](#パッケージ照合)の一括 ZIP を除き、要求ごとの上限は 25 秒、4 MiB。接続先には IP アドレスや取得対象の製品名が伝わる。端末の資産情報は送らない。失敗時は SQLite の前回成功分を維持する。
- 自動テストは固定データを使う。実際の公開元との互換性を確認するときのみ、ルートで `cargo test --locked -p stacklens-infra check_live_feeds -- --ignored --nocapture` を実行する。

## ランタイムのサポート期限

Homebrew の公式 Formula で確認した安定版が対象。端末の時計から UTC の基準日を渡し、閲覧時に保存済みの予定と比較する。期限や系列が不明、開始前、未同期の場合はサポート中と判定しない。個別の脆弱性や配布元の延長サポートは扱わない。

- PHP 7 以降はメジャー・マイナーで照合する。[PHP 公式のサポート表](https://www.php.net/supported-versions.php) に対応する [endoflife.date の PHP データ](https://endoflife.date/php) を利用する。StackLens では通常サポートとセキュリティ修正の各期限を当日まで有効とし、翌日から状態を切り替える。
- Node.js は v4 以降のメジャーごとに [公式スケジュール](https://github.com/nodejs/Release#release-schedule) を利用する。`maintenance` 当日からメンテナンス、`end` 当日から [EOL](https://nodejs.org/en/about/eol) として扱う。メンテナンス開始日が未定なら終了前のフェーズは不明とする。

## macOS の更新候補

[SOFA v2](https://sofa.macadmins.io/feed/) の macOS データで、最新のスキャン結果を `Latest` と `SecurityReleases` の版・`AllBuilds` の組に照合する。スキャン失敗時に以前のビルドを流用しない。既知の組で同じメジャーに新しい版があれば更新候補とし、上位メジャーの最新版を移行候補として別に示す。ビルド番号の大小では新旧を判定しない。古いリリースなどでビルド情報がない場合は判定できない。

対象機種や個別の提供状況は未確認。実際の適用可否は Mac のソフトウェアアップデートと [Apple の公開情報](https://support.apple.com/en-us/100100) で確認する。StackLens は更新を実行しない。

## Composer の更新手順

各実体の「Update this copy」で、対象パスと配布元を確認する。「Public data」で同期した配布元の安定版と、GHSA に記載された系列ごとの修正版は別々に示す。未同期なら入手できる版は不明。配布情報だけでは手元の環境での適用可否は分からない。

- [Homebrew の Formula 情報](https://formulae.brew.sh/api/formula/composer.json)を参照する。[upgrade](https://docs.brew.sh/Manpage) のコマンド例は確認済みの標準プレフィックス 2 種類の固定文字列に限る。複数の keg がある場合は更新後も古い実体が残り得る。
- 手動 PHAR は [配布版一覧](https://getcomposer.org/versions)と[公式ダウンロード](https://getcomposer.org/download/)を参照する。PHP との互換性と配布物のチェックサムを確認し、該当ファイルだけを差し替える。

パスをシェル命令に展開しない。更新は利用者が行い、その後スキャンで確認する。

## Composer の判断材料

「Public data」で GitHub・EPSS・CISA KEV を個別に同期し、各コピーの「Upstream matches」を開く。各情報源の取得時刻と、次の基準日を区別する。欠損は不明のまま保持する。

- CVSS は GitHub のアドバイザリに記載された技術的深刻度。基準はアドバイザリの更新日。
- [FIRST EPSS](https://www.first.org/epss/data.html) はスコア基準日から 30 日以内の悪用確率の予測。日次の全件 CSV を取得する。配布元の 302 だけは同一ホストの日付付きファイルに限定して 1 回追跡する。標準ライブラリにない gzip 展開のため Infra に限って `flate2` を追加し、展開後は 24 MiB に制限する。
- [CISA KEV](https://www.cisa.gov/known-exploited-vulnerabilities-catalog) は悪用の確認実績。カタログの公開日と各 CVE の掲載日を表示する。未掲載から悪用の有無は判断できない。

外部への CVE 別問い合わせは行わない。保存済みの全件データから CVE ID の完全一致で取得し、複数の別名は個別に表示する。CVE がない場合も CVSS は独立して表示する。

## 判定と優先順位

「What to do next」は [Domain の規則](../crates/domain/src/priority.rs) に従い、KEV 掲載かつ利用確認済み、その他の KEV 掲載、サポート終了、その他の脆弱性、通常の OS 更新候補の順に示す。同じ区分の脆弱性は利用確認・外部公開確認・CVSS 降順で比較し、同順位は製品名、パス、GHSA で安定させる。情報がない場合も候補に残す。Homebrew の修正が未確認なら配布元の確認を促す。

「ダッシュボード」の「次にすること」には、App が決めた順に、同じ Composer の実体や同じパッケージ管理ツールの環境・プロジェクトをまとめて表示する。件数はまとめた後の対応項目数で、勧告数や安全性の評価とは異なる。個々の位置、勧告、対応判断は展開して確認できる。待機中・公開日不明の候補は別に表示する。

サイドメニュー（狭い画面では左上のメニュー）で表示する項目を切り替える。検索条件や未保存の入力は画面内の移動で保持する。ヘッダーの「使い方」は公開ガイドを別タブで開く外部リンク。「設定とプライバシー」では更新の待機期間を設定し、オフラインのポリシーを確認できる。

観測した対象に必要な同期先と未確認の理由を案内する。移動だけでは同期しない。候補の「Review details」で導入先を確認し、「Back to review」で元の候補に戻れる。画面上部の最終スキャン日時は端末とローカルプロジェクトを分けて表示する。

現時点で利用と外部公開の観測手段はない。PATH の優先順から推定せず、どちらも不明として扱う。EPSS は予測の参考値であり、順位への加点には使わない。

| 判断材料 | 用途 |
| --- | --- |
| [OSV](https://osv.dev/)・配布元のアドバイザリ | パッケージ識別子、影響範囲、修正版を照合する |
| [SOFA](https://github.com/macadmins/sofa)・Appleの公開情報 | macOSのリリース系列、ビルド、セキュリティ修正を確認する |
| 公式サポート情報・[endoflife.date](https://endoflife.date/) | 通常サポートとセキュリティサポートの期限を区別する |
| CVSS・[EPSS](https://www.first.org/epss/)・[CISA KEV](https://www.cisa.gov/known-exploited-vulnerabilities-catalog) | 技術的な深刻度、悪用確率の推定、悪用の確認実績を区別する |

可能な場合はPackage URL（PURL）を記録する。名前だけの一致や上流のバージョン番号だけでは影響を断定しない。配布元による修正のバックポートも考慮し、上流の修正版と手元の導入経路で入手可能な版を分ける。

悪用が確認され、利用中の実体に影響する項目を優先して提示する。利用状況や外部公開の有無は確認できる場合だけ判断材料にする。各項目には根拠、参照先、修正版の有無、次に取れる行動を添える。

## ダッシュボードの保留とエージェント連携

「次にすること」の「保留にする」で、理由と UTC の見直し日を登録する。見直し日は初期値が 30 日後で、将来の日付に変更できる。複数の検出がある場合は「対象パッケージを見る」または「勧告を見る」を開き、保留するものを選ぶ。保留した検出を除いてからカードをまとめ、残りがないカードだけを対応グループ数から外す。「保留中」で理由を確認し「保留を解除」で戻せる。見直し日以降に画面を読み直すと再び候補に入る。保留はスキャン結果、脆弱性の件数、SBOM を変えない。

依存関係と Composer 本体は既存のリスク受容の判断を使う。対象の位置、版、勧告が一致する場合に限り保留が続く。macOS とサポート終了のランタイムでは `POST /update-decisions` が端末と公開データの世代を検証し、SQLite の `update_holds` に記録する。未読の保存データで候補を隠さない。端末・プロジェクトのスキャンと公開データの同期は独立している。

更新候補のカードまたは依存パッケージの検出詳細で「エージェントに相談」を押す。表示中の対象に限った下書きを編集して「プロンプトをコピー」または「ChatGPT（Codex）で開く」を選ぶ。後者は [デスクトップアプリの新規チャット](https://learn.chatgpt.com/docs/app/commands) へリンクで下書きを渡す。送信、更新、作業ディレクトリの指定は自動で行わない。開けない場合と長い下書きにはコピーを使う。既定の下書きにパス、判断メモ、GitHub トークンを含めない。コピーや引き渡しの前に、非公開の名前と編集内容を確認する。

## スキャン結果と対応履歴

照合結果は「該当あり」「照合済み・該当なし」「判定不能」「対象外」「確認失敗」を区別する。情報源が古い場合はその旨を示す。検出がゼロでも、調査できなかった対象を確認できるようにする。

「Upstream matches」の「Decision」で、実体のパスと GHSA ごとに判断を記録する。「Decision history」に変更日時、理由、参照したスキャンと世代を新しい順で残す。判断はローカル DB に保存し、SBOM に含めない。スキャンや公開情報が変わった場合は以前の画面からの変更を拒否する。

優先一覧でも実体・GHSA ごとの最新の判断と期限を確認できる。同じ観測で内容が変わらない再送は履歴に追加しない。詳細の入力は同じ画面内の一覧との往復中に対象別に保持する。保存を拒否された下書きはページ内で一時表示する。新しい観測に自動適用せず、再読み込みやページを閉じると失われる。

対応状況は未対応、調査中、対応予定、リスク受容、誤検知、対応済みで管理する。リスク受容には理由と見直し期限を記録する。再スキャン時に前回の対象を確認できなかった場合は自動で解消扱いにしない。

たとえばHomebrew版のComposerを更新しても、手動配置したPHARに同じ脆弱性が残っていれば、PHAR側の検出は未対応のまま残す。

### 再確認の根拠

「Recheck history」で初回の検出から最新までを実体・GHSA ごとに確認する。スキャン番号、版、パス、アドバイザリの世代と修正版が残る。同一スキャンでの再同期と端末の変化を分け、異なるスキャンなら差分にも移動できる。

- 次のスキャンや Composer の同期成功で組が変わる直前に、SQLite の同じトランザクションでスキャン番号と世代を保存する。Composer の公開応答は参照された世代ごとに 1 件残す。過去に保存していない世代や組は推定しない。履歴の自動削除は行わない。
- [差分](../crates/domain/src/diff.rs)で実体を一意に追え、以前の範囲と修正版が今も確認でき、版が修正版以上に上がって現在の影響範囲をすべて外れた場合に、[修正版を確認済み](../crates/domain/src/verification.rs)とする。Homebrew 独自の修正状況は引き続き未確認。
- 版不明、消失、読み取り失敗、系列の取り違えが疑われる場合や、公開情報だけの変更は解消の根拠にしない。修正版の確認後に該当版へ戻った場合は再検出を示す。これらの照合で利用者の判断は書き換えない。

## ローカルプロジェクト

「ローカルプロジェクト」の「追加」で macOS のフォルダ選択画面を開き、プロジェクトのルートを選ぶ。探索範囲を確認して「このフォルダを登録してスキャン」を押す。個別の再試行は「このフォルダをスキャン」、有効な登録すべての再確認は「プロジェクトをスキャン」を使う。手入力する場合は「パスを手入力」で絶対パスを指定する。

`POST /projects/pick` は Host・Origin・CSRF の検証後、[フォルダ選択](../crates/infra/src/projects/picker.rs)をブロッキングタスクで呼び出す。固定の `/usr/bin/osascript` と固定引数を使い、選んだパスだけをブラウザーに返す。キャンセル時はパスを返さず、起動失敗時は手入力を案内する。選択だけでは登録もスキャンもしない。確定時の `POST /projects` で手入力と同じ検証と保存を行う。

新規登録・解除後の再登録時にサブフォルダ探索を既定で有効にする。画面で登録を確定すると、選択した範囲でそのフォルダだけをスキャンする。初回の結果保存に失敗した場合も登録は残す。従来の add 操作は登録のみ。既存の有効なプロジェクトは同じパスを再度登録しても設定を維持し、探索設定のない従来の登録は直下だけを対象とする。`POST /projects` で対象 ID と subfolders または root を指定したとき、登録済みで有効な対象だけを再スキャンする。探索範囲と最新の結果は同じトランザクションで保存する。登録解除時に探索設定を解除する。追加探索は最大 8 階層、4,096 ディレクトリ、50,000 エントリ、64 ロックファイル、合計 32 MiB。隠しフォルダ、node_modules、vendor、build、dist、target、coverage とリンクを除外する。相対パスでロックファイルを区別し、上限到達・列挙失敗時は未確認として表示する。

プロジェクトのスキャンは端末スキャンとは別の操作。Remove で以後の収集を止める。正規化したパスと観測履歴は SQLite に残る。対象ディレクトリ直下の composer.lock と package-lock.json 各 16 MiB までを読み、同じバイト列から SHA-256 を記録する。作業ツリーに未コミットの変更を含み得るため、.git/HEAD と単純なローカルブランチの参照値は参考情報。コミットとの一致は保証しない。登録したフォルダの直下に .git がない場合、読み取れない場合、未対応の参照形式を区別して保存する。親フォルダは探索せず Git コマンドも実行しない。旧版で理由を記録していない場合は再スキャンで確認できる。

Infra に rustix と sha2 を追加。標準のパス検査と open を分けると途中のリンク差し替えが起き得るため、ディレクトリ記述子を起点に openat と NOFOLLOW で各要素を開く。標準の Hash は永続化用の安定したファイル識別値を保証しないため、sha2 を使う。

同じ読み取りで [Composer](https://getcomposer.org/doc/01-basic-usage.md) の packages / packages-dev と [npm](https://docs.npmjs.com/cli/v11/configuring-npm/package-lock-json/) lockfileVersion 2・3 の packages を解析する。Composer は数字 3 要素の安定版（先頭 v を許容）。npm は [SemVer 2.0.0](https://semver.org/spec/v2.0.0.html) のプレリリースとビルド情報を含む元の文字列を保持する。別名、開発ブランチ、ローカル参照などは版未確認。npm は node_modules 配下の位置を保持し、ワークスペースの任意パスや配布 URL は取り込まない。ロック内容はインストール済みの証明には使わない。

## パッケージ照合

Public data の Packagist / npm で [OSV のエコシステム別 ZIP](https://google.github.io/osv.dev/data/) を個別に同期する。大容量のため手動のみ。上限は順に 64 / 384 MiB、180 秒。標準ライブラリと flate2 には ZIP コンテナの解析がないため、Infra に zip の Deflate 対応のみ追加。ディスクに展開せず 50 万項目、GHSA 1 件 1 MiB、展開合計 128 MiB、抽出後 4 MiB を上限とする。

対象は撤回されていない GHSA の [OSV ranges](https://ossf.github.io/osv-schema/) の SEMVER / ECOSYSTEM。導入版と last_affected は含み fixed は含まない。エコシステムと名前の完全一致を前提に、Composer は安定版、npm はプレリリースを含む SemVer の優先順位で比較する。ビルド情報は順位に含めない。比較不能、列挙版のみ、データなしは未確認。MAL 等の他の ID は対象外。該当なしはこの範囲での結果。端末スキャンのグローバル環境とプロジェクトごとの直近の観測を、保存済みの公開情報でオフライン照合する。過去の入力はスキャン履歴・同期世代ごとの抽出データに保持。再同期失敗は前回成功分を維持する。

v0.1.5 以降に同期した OSV の CVSS v3.0・3.1 基本ベクトルを [FIRST の計算式](https://www.first.org/cvss/v3.1/specification-document) で評価する。基本値がないときは GitHub の公表区分があれば表示する。旧キャッシュも照合に使えるが、重大度を取得するには再同期する。修正版は該当区間の fixed が明確な場合だけ示す。導入可否や他の脆弱性の修正は保証しない。EPSS と KEV は Composer 本体と同様に CVE ごとに照合する。

「Dependency vulnerabilities」は npm / Packagist、パッケージ名、GHSA の組ごとに 1 件と数える。登録中のローカルプロジェクトとグローバル環境だけを含み、同じ環境に複数の位置があれば展開して区別できる。重大度不明と、照合自体が未確認のエントリーは別に表示する。重大度で絞り、環境を展開して「Inspect finding」で詳細を確認する。端末とプロジェクトを合わせた優先候補では位置ごとに KEV・CVSS を既存の規則に従って扱う。GitHub の履歴は引き続き「Impact by product」で確認する。

「Inspect finding」または「Review decision」から状態・理由・見直し期限を保存する。対応判断はエコシステム、環境、ロック内の位置または導入パス、パッケージ名、GHSA ごとに区別する。版とスキャン ID、同期世代を記録し、再スキャン後は前の判断と区別する。「Package decisions」から解除済みを含む履歴を確認できる。Done は修正を保証しない。変更で検出や優先候補を消さず、SBOM に判断を含めない。

### プロジェクト指定と導入済みツール

プロジェクト直下の各設定 64 KiB、全体で指定128件、ツール別に配置先の直下256項目まで。数字1〜3要素と先頭 v を読み、版ディレクトリ直下の bin/php または bin/node の通常ファイルを確認。実行せず、配置名に基づく観測に限る。完全一致でも利用中かは不明。部分指定、複数候補、動的指定、別名、未導入は未確認。親設定、優先順位、環境変数による配置変更、フックは解決しない。

- [mise](https://mise.jdx.dev/directories.html) の mise.toml / .mise.toml の [tools] 内の php・node の文字列または配列と ~/.local/share/mise/installs/{php,node}。コメントや複数行文字列を設定と誤認しないよう、標準ライブラリにない TOML 構文解析を Infra の toml に限定して追加。
- [asdf](https://asdf-vm.com/manage/configuration.html) と共有可能な .tool-versions の php・nodejs（node も許容）を記載順に ~/.asdf/installs/{php,nodejs} と比較する。ファイルから管理元を断定しない。
- [nvm](https://github.com/nvm-sh/nvm#nvmrc) の .nvmrc と ~/.nvm/versions/node を比較。端末スキャンでは確認した Node.js の各 prefix を既存の npm グローバル収集にも渡す。

## GitHub の依存パッケージと最新版の比較

「設定とプライバシー」で外部への最新版照会を許可する。既定はオフ。許可だけでは通信しない。「GitHub 連携」→「依存パッケージの最新版を確認」で個別または「すべて選択」を使い、非公開名を除外して「送信する名前と送信先を確認」を開く。「選択した名前を送信して確認」を押すと、複数リポジトリの同じ名前を送信先ごとにまとめて 1 件ずつ照会する。キャンセル・画面移動で後続を止める。3 件連続で通信に失敗した場合も中断する。結果は画面内に限り、許可設定は端末の DB に保存する。

対象は有効なリポジトリで直近の SBOM 取得に成功し、名前を検証できた npm・Composer パッケージ。ローカルの `POST /github/versions` は照会ごとに設定と登録・取得済みの名前を検証する。GitHub トークン、リポジトリ名、導入版は外部に渡さない。[npm](https://github.com/npm/registry/blob/main/docs/REGISTRY-API.md) では latest タグ、[Packagist](https://packagist.org/apidoc) ではタグ付きの版から最大の安定版を調べる。比較先は 3 要素の安定版に限定し、観測版が範囲指定などで比較できない場合は未確認にする。更新の推奨や実行は行わない。[プライバシー](../site/privacy.html#registries)・[セキュリティ](../site/security.html)も参照。

## GitHub の権限と解除

「GitHub」で owner/repository を選択。初期は選択なし。選択・解除・通常のスキャン・画面表示では GitHub 連携の通信は行わない。公開フィードの匿名同期とは独立。個人用の [fine-grained PAT](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens) を選択リポジトリ限定・短期で発行する。

| 操作 | 読み取り権限 |
| --- | --- |
| [一覧を取得](https://docs.github.com/en/rest/repos/repos#list-repositories-for-the-authenticated-user) | Metadata |
| [依存パッケージ](https://docs.github.com/en/rest/dependency-graph/sboms) | Contents |
| [アラート](https://docs.github.com/en/rest/dependabot/alerts#list-dependabot-alerts-for-a-repository) | Dependabot alerts |
| [Issue を取得](https://docs.github.com/en/rest/issues/issues#list-repository-issues) | Issues |

必要な操作の権限だけを付ける。トークンは一括同期ごとに 1 回入力する。ブラウザーで一覧からの選択を待つのは最大 5 分。完了・中止・画面移動で破棄する。サーバーはローカルの Authorization ヘッダーから受け取り、固定ホスト api.github.com への GET でのみ使用する。curl の標準入力を使用し、引数・環境変数・DB・セッション・ログ・Inertia props・SBOM に残さない。自動リダイレクトは無効。依存パッケージは GitHub の生成依頼後、同じリポジトリの UUID のみを用いて準備状況を最大 8 回確認する。取得先は HTTPS の dgpproduction.blob.core.windows.net/sbom-reports/ に限定し、トークンを渡さない。一時 URL は標準入力で渡し、保存しない。宛先変更や失効時には前回の結果を残す。ブラウザーのパスワード保存は避ける。Disable で再取得を止め、過去の観測は残す。無効なリポジトリは登録一覧と取得候補の末尾にまとめ、グループ内の順序を維持する。「リストから削除」を確定すると、同期を停止し、登録一覧と製品別の集計から外す。GitHub 側に変更は加えない。過去の記録はローカルに残し、再登録すると同じ ID で参照できる。トークン自体の失効は GitHub の Developer settings で行う。401 は認証エラー、403 は権限や制限、404 は非公開・権限や機能の不明も含む。失敗時もローカルの操作を継続できる。

「未完了の Issue」は state=open の一覧を起票日時の降順で読み、pull_request を含む行を除く。1 ページ 100 件（PR を含む）、最大 100 ページ。次のページ番号だけを検証し、同じリポジトリの固定 URL を組み立て直す。途中で失敗した場合は直前の完全な一覧を保持する。番号、題名、起票日時、新着の印を既存の github_history に情報源 issues として保存する。初回は新着扱いせず、前回成功時の取得開始日時以降の起票で、前回の一覧になかったものを次の成功まで新着とする。連携停止中はホームに集計しない。コメントやクローズ済みの問い合わせは追跡しない。SBOM と影響判定の入力にも使わない。

Issue、依存パッケージ、Dependabot アラートは独立に選択し、初期選択は Issue のみ。未実施の依存確認は分母に含めない。失敗時はリポジトリと項目の組だけを再選択でき、トークンは再入力する。

依存関係の同期では、GitHub の文書名の `com.github.` 接頭辞の有無を考慮して所有者名とリポジトリ名を照合する。リポジトリ本体を示す `DESCRIBES` の参照先は依存に数えない。Dependency Graph の SPDX 2.x からパッケージ識別子・名前・版・エコシステムを取り込む。アラートは Dependabot の状態を限定せず、番号・マニフェスト・パッケージ・GHSA/CVE・状態から参照先を組み立てる。各応答 16 MiB、アラート 100 件 × 100 ページまで。次ページは Link の after カーソルだけを固定 URL に付ける。通信失敗・上限超過では部分結果を採用しない。無効化が明示された場合は区別し、権限など原因が不明なら未確認。情報源別に取得履歴と最後の成功を保持する。一括同期では情報源ごとに成功数とエラーの内訳を表示する。どちらも取得開始時刻を記録し、対象コミットは不明とする。GitHub の状態変更やローカルの判断の自動変更は行わない。

## 影響先の比較

ダッシュボードは有効な GitHub リポジトリごとに、保存済み SBOM の npm・Packagist の影響範囲該当と未対応の Dependabot アラートを集約する。同一リポジトリ・製品の GHSA・CVE の重複はまとめ、ローカルの対応判断とは分ける。「検出を確認」で観測版、勧告別の修正版、取得日時と根拠を確認できる。修正版は最新リリースを意味しない。未取得、前回の失敗、照合対象外や不完全な範囲は区別する。取得済みの履歴だけを使用し、ページの表示で外部に問い合わせない。

「Impact by product」で製品を選び、GHSA・CVE を開く。[App](../crates/app/src/impact.rs) はエコシステムと製品名が一致するときだけ、別名の重なりをたどる。Composer 実行ファイルは composer/composer に対応。グローバル環境、ロック内の位置、GitHub の SPDX をそれぞれ照合し、Dependabot の状態と並べる。Other observations で同製品の未確認・該当なしの観測を参照できる。版・コミット・時点の一致は推定しない。

画面には各対象の直近の記録を表示する。同期できないときは保存済みの結果とエラーを表示し、無効化済みの対象には Inactive と表示する。1 つの対象の修正・非該当・却下は他の対象の解消を意味しない。既存の対応記録と CycloneDX 出力の範囲は変更しない。

## ダッシュボードの操作テスト

Web のビルド後、web/ から Google Chrome のある環境で `node --test tests/browser.mjs` を実行する。開発用の playwright-core でビルド済みの画面を操作し、固定の Inertia 応答を返す。ユーザーのサーバー、DB、公開フィードには接続しない。公開情報の同期後は操作した行へ、履歴の比較後は選択した 2 回を含む URL の #changes へフォーカスを戻す。

### nodebrew の npm グローバル環境

端末スキャンで ~/.nodebrew/node/vX.Y.Z 直下の bin/node が通常ファイルなら、各版の lib/node_modules を調べる。版ディレクトリの列挙は 256 件、他の prefix と合わせて 64 環境まで。current のリンクは追わず、同じ実体の明示指定は重複させない。独自の配置は STACKLENS_NPM_PREFIXES に実体の絶対パスをコロン区切りで指定して起動する。検出は実行中の版を示さない。

### パッケージ照合の読み方

Package checks はグローバル環境と登録中のプロジェクトが対象で、解除済みの最終記録も任意で含められる。読めなかったロックは検索語に関係なく表示する。範囲を評価できなかったアドバイザリは該当と区別し、ID から参照できる。

検索語に一致する全件から、既定ではアドバイザリ該当分だけを表示する。未確認・一部未確認と全件の表示に切り替えても検索語は維持される。表示は 1 ページ 200 件。名前・版・場所・アドバイザリ ID で絞り込める。該当する情報と解釈できない範囲が併存する場合は両方に数える。未同期、同期失敗で使えるデータがない場合、版・識別子・影響範囲の問題を区別する。同期失敗時も前回の保存分があれば照合を続ける。

### プライバシーとセキュリティのポリシーの保守

[プライバシーポリシー](../site/privacy.html) と [セキュリティポリシー](../site/security.html) の HTML と表示用の CSS・SVG を [Web 層](../web/src/policies.rs) でビルド時に同梱する。外部リンク以外は相対パスを使い、配布物と Pages で同じ内容を表示する。アプリでは Dashboard から開ける固定の GET 経路に限定し、通常の Host・Origin 検証を維持する。[非公開報告窓口](../SECURITY.md) の有効性も配布前に確認する。収集対象、保存・削除方法、通信先や送信内容を変える場合は、同じ PR で対象版、変更内容、日英の案内と Dashboard のオフライン説明を確認する。アプリから公開サイトの本文を自動取得しない。外部リンクを開く操作と、スキャン・照合を区別する。サイトの公開ファイル、リンク、公開フィードのホスト名は `node --test scripts/site.test.mjs` で確認する。

## 開発版での検出結果の表示

ローカルプロジェクト、ロックファイル内の各パッケージ、GitHub 連携、ダッシュボードの GitHub 集計では、[共通の右パネル](../web/resources/js/FindingsDrawer.svelte)で「検出を確認」を開く。開閉では URL や背景の検索条件を変更しない。対象の名前を上部に示し、閉じるボタン、Esc、背景のクリックで元の操作に戻す。狭い画面では全幅を使う。公開データなど別のカテゴリへのリンクは明示的な移動として扱う。

ローカルの個別行はフォルダ、ロックファイルを含む位置とパッケージ名のすべてが一致する記録を表示する。対応の記録とエージェント用の下書きはパネル内で操作できる。GitHub は保存済みの照合結果とアラートを表示する。パネルを開くだけでスキャンや外部通信は発生しない。

## 画面の言語

Web 層の [言語設定](../web/resources/js/i18n.svelte.ts) がブラウザーの言語と利用者の選択を読みます。手動選択時にブラウザーの同一オリジンの localStorage に `stacklens.language`（ja / en）だけを保存し、保存できなくても画面内では切り替えられます。ポリシー本文は日本語です。

固定ラベルには `tr`、既知の状態・エラー表示には `describe` と [辞書](../web/resources/js/ja.ts) を使います。未登録の状態は原文のまま表示します。判定、送信値、パッケージ名、パス、入力内容には翻訳を適用しません。辞書とテンプレートは `npm run check`、切り替え時の状態保持と通信の有無は `node --test tests/browser.mjs` で検証します。

## 更新候補の待機期間

[Domain](../crates/domain/src/cooldown.rs) が公開日時と確認時刻から優先表示の時期を決める。[App](../crates/app/src/cooldown.rs) が候補を分け、設定を読み書きするポートを提供する。SOFA の ReleaseDate を UTC の日付で扱い、CVE の件数や一覧があるリリースをセキュリティ修正とみなす。勧告の更新日や同期日は修正版の公開日に使わない。脆弱性やサポート終了の判定・履歴は変更しない。設定が読めなければ警告し、既定の 7 日・セキュリティ修正の即時警告を用いる。

`POST /cooldown` で 0〜30 日と例外の有無を端末の SQLite に保存する。v0.1.7 で保存した 31〜365 日は読み込み時に 30 日として扱い、セキュリティ例外の選択は維持する。再保存するまでは元の設定を書き換えない。旧 DB の読み取りではテーブルを作らず、書き込み時に追加する。再判定はダッシュボード取得時に行う。

### バックアップとオフライン復元

標準の SQLite 保存先でのみ利用できる。設定の `POST /backups` は CSRF 検証後に SQLite のオンラインバックアップ API で一貫したコピーを作る。GET では一覧用 ID だけを読み、鍵やファイルを返さない。開発版は `web/storage/backups`、配布版は [保存フォルダの隣](guide/manage.html#backup) に置く。定期保存と自動削除はしない。

開発版のコマンドは `web/` でサーバーを終了し、`./target/debug/stacklens backup`、`./target/debug/stacklens backups`、`./target/debug/stacklens restore ID --confirm`。開発版では元の .env が必要。配布版はデータと .env を両方失った場合に初回起動前の復元が可能。スナップショットには SQLite と APP_KEY、照合用 SHA-256 を保存する。暗号化や作成者の認証は行わない。

App の restore が検証、退避、切替の順を保証する。Infra は所有者だけが読めるフォルダにコピーし、鍵とチェックサム、SQLite の整合性と外部キーを確認する。復元中はサーバーと同じディレクトリロックを保持し、退避に失敗したら置換しない。破損した現行 DB は rescue- で始まるフォルダに退避し、復元候補にしない。
