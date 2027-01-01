# StackLens の開発ガイド

このリポジトリ全体に適用する。StackLens は個人の開発者が自分の Mac で資産を棚卸しし、更新の優先順位と対応結果を確認するためのローカルファーストなツール。

## 作業を始めるとき

1. [設計方針](docs/README.md)で判断の単位とデータの扱いを、[ロードマップ](docs/ROADMAP.md)で対象と完了条件を確認する。計画中の機能を実装済みと仮定しない。
2. 変更するユースケースを呼び出し元からポート、実装、テストまでたどる。最初の例は `POST /scans` → `scan_device` → `inspect_os` → `ReleaseSource::read`。実行時の呼び出し順と下表の依存方向を区別する。
3. 今回観測できる振る舞い、失敗時に残す情報、対象外の作業を決める。変更はその振る舞いを検証できる範囲に絞る。

## 依存方向とテストの置き場所

| 層 | 許可する内部依存 | 実装と検証 |
| --- | --- | --- |
| [Domain](crates/domain/src/lib.rs) | なし。外部 crate も使わない | 値の検証、同一性、判定規則を純粋な Rust で表す。`MacOsRelease::parse` のように不完全な入力と境界値を単体テストする。 |
| [App](crates/app/src/lib.rs) | Domain のみ | ユースケース、必要な操作を表す trait、結果とエラーを定義する。フェイクを渡し、成功・対象外・失敗時の戻り値と副作用を検証する。 |
| [Infra](crates/infra/src/lib.rs) | App、Domain | OS、ファイル、SQLite、外部サービスとの入出力を実装する。生データとエラーを内側の型に変換する。固定入力や一時 DB で検証し、実機確認は分ける。 |
| [Web](web/src/lib.rs) | App、Infra | Laravel Rust 側で実装を組み立て、HTTP を検証し、App の結果を Inertia props に変換する。[Svelte](web/resources/js/Dashboard.svelte) は表示と操作を担う。拒否されるリクエストと各表示状態を確認する。 |

- Domain と App からファイル、環境変数、時計、プロセス、ネットワーク、DB を直接読まない。必要な時刻等は値で渡し、入出力が必要なら App に用途を絞ったポートを置く。フレームワークの型、DB 行、HTTP ステータスを持ち込まない。
- たとえば保存を追加するなら、App で「1 回分の記録」を定義し、フェイクで保存失敗を再現する。トランザクションは Infra、実装の注入は Web が担う。SQL や Svelte に業務判定を重複させない。
- Web のリクエスト処理から同期的なスキャン等を呼ぶ場合は `spawn_blocking` 等で切り離す。Rust の `#![forbid(unsafe_code)]` を維持する。
- Rust の直接依存を追加するときは、必要性、配置する層、既存の手段で足りない点を説明し、マニフェストと [許可リスト](scripts/check-layers.mjs) の差分を一緒に確認する。検査を通すために層の制約を緩めない。開発用・ビルド用・条件付き依存も検査対象。標準ライブラリ経由の I/O、推移依存、npm 依存、ロジックの配置は別途レビューする。

## 守るべき振る舞い

- 一般ユーザー権限でメタデータを読む。検出したバイナリやプロジェクトのスクリプトをそのまま起動しない。既存の `SystemRelease` は固定パスと固定引数を使い、環境をクリアしている。更新コマンドは自動実行しない。
- スキャンと公開データの同期を分離する。照合は端末内で行い、資産一覧やテレメトリーを送信しない。GitHub 連携は初期無効、選択された対象の読み取りに限る。
- Web はループバック限定。資産を扱う経路で Host・Origin の検証を維持する。書き込みを GET に追加しない。変更操作では CSRF 対策と、拒否時に副作用がないことをテストする。
- 導入元と実体を区別する。未確認、確認失敗、対象外を「該当なし」や「解消」に変換しない。観測結果と脆弱性の判定、利用者の対応状況は別々に扱う。
- テストには架空の資産と固定データを使う。個人の DB、認証情報、実際のローカルパスを fixture、ログ、SBOM に混入させない。既存の `.env` やアプリケーションキーを上書きしない。

## 変更を確認するとき

[CI](.github/workflows/check.yml) と [開発環境](docs/README.md#開発環境) を参照する。Rust の依存や境界を変えたらルートで依存検査を実行する。コアの変更はルートで次を実行する。

```sh
node scripts/check-layers.mjs
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
```

`web/` はルートの Cargo workspace から除外されている。Web または Web が利用する公開 API を変えたら、別途ルートから次を実行する。

```sh
cd web
cargo fmt --check
npm ci --no-audit --no-fund
npm run check
npm run build
cargo test --locked
cargo build --locked
node --test tests/dashboard.mjs
```

HTTP 経路を変えたら [起動手順](docs/README.md#webの起動) に従い、正常な表示と不正な Host・Origin の拒否も確認する。文書のみの変更ではリンク、コマンド、現状との整合を確認する。

完了時は変更した振る舞いと検証結果、未確認事項を報告する。利用方法や設計が変わったら関連文書を更新し、ロードマップの完了条件を満たした項目だけを完了にする。
