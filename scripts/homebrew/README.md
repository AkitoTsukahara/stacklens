# Homebrew 公式向けの導入検証

[公式登録の追跡](https://github.com/AkitoTsukahara/stacklens/issues/156)用の候補。現在の利用者向け配布先は [専用 Tap](https://github.com/AkitoTsukahara/homebrew-stacklens) と GitHub Releases。通常の更新でこのファイルからインストールしない。

## 更新方法

1. 最新の公開タグのコミットとリリースノートの SHA を照合する。タグを移動したり配布用バイナリに差し替えたりしない。
2. `url` のタグを更新する。同じ URL を `curl -fL --proto '=https' --proto-redir '=https' -o source.tar.gz` で取得して `shasum -a 256 source.tar.gz` の結果を `sha256` に設定する。
3. [検証ワークフロー](../../.github/workflows/source-formula.yml) は一時的な Tap でビルド・導入後、バージョン表示、起動、ループバックの応答、テスト用データの作成と削除後のコマンドの撤去を確認する。専用 Tap と同じ名前のコマンドを使うため、通常の Mac では共存させない。

## 掲載前の確認

- [採用条件](https://docs.brew.sh/Acceptable-Formulae) とリポジトリの公開期間・利用実績を確認する。テスト用 Tap の成功だけで homebrew/core の審査は完了しない。
- 公式用のクリーンな環境で Formula/s/stacklens.rb に配置し、`HOMEBREW_NO_INSTALL_FROM_API=1` を設定して `brew install --build-from-source stacklens`、`brew test stacklens`、`brew style stacklens`、`brew audit --new --strict stacklens` を行う。次の安定版が出ていれば先に候補を更新する。
- 公式への提出は [貢献手順](https://github.com/Homebrew/homebrew-core/blob/HEAD/CONTRIBUTING.md) に従う。掲載後に専用 Tap からの切り替え方法を確認し、ガイドを更新する。
