import type { Checks, Priority } from './checks'
import type { PackageCheck } from './Packages.svelte'
import type { Risk } from './PackageRisk.svelte'
import { describe, language } from './i18n.svelte'

type Target =
  | { rows: Priority[], current?: string | null }
  | { pkg: PackageCheck, risk: Risk }

// Only copy identifiers. Free text, file paths, URLs, commands and user notes
// never belong in the generated instructions, even for a local handoff.
function identifier(value?: string | null) {
  return value && /^[a-z0-9][a-z0-9.+_-]*$/i.test(value) ? value : describe('unknown')
}

function advisory(risk: Pick<Risk, 'id' | 'fixed' | 'cvss' | 'evidence'>, ja: boolean) {
  const evidence = risk.evidence.map(e => identifier(e.cve) + (e.listedOn ? ' (CISA KEV)' : ''))
  return [identifier(risk.id), ...evidence, risk.cvss != null && 'CVSS ' + risk.cvss,
    (ja ? '開発元の修正版 ' : 'Upstream fix ') + identifier(risk.fixed)].filter(Boolean).join(' · ')
}

function dependency(pkg: PackageCheck, risk: Risk, ja: boolean) {
  const global = pkg.scope.startsWith('Global · ')
  const name = /^@?[a-z0-9_~-][a-z0-9._~-]*(\/[a-z0-9_~-][a-z0-9._~-]*)?$/i.test(pkg.name)
    ? pkg.name : describe('unknown')
  const scope = global ? (ja ? 'グローバル環境' : 'Global environment')
    : pkg.source === 'npm' ? 'package-lock.json' : 'composer.lock'
  return [pkg.source === 'npm' ? 'npm' : 'Composer', scope, name, identifier(pkg.version),
    describe(risk.severity), advisory(risk,ja),
    !pkg.complete && (ja ? '一部の照合は未確認' : 'Checks incomplete')].filter(Boolean).join(' · ')
}

function priority(item: Priority, checks: Checks, current: string | null | undefined, ja: boolean) {
  if (item.package != null) {
    const pkg = checks.packages?.[item.package]
    const risk = pkg?.risks.find(r => r.id === item.advisory)
    return pkg && risk ? dependency(pkg,risk,ja) : describe('unknown')
  }
  const labels = [describe(item.kind), describe(item.reason)]
  if (item.source === 'composer') {
    const copy = checks.composer.find(c => c.path === item.path)
    const finding = copy?.findings.find(f => f.id === item.advisory)
    const method = copy?.guidance?.source
    return ['Composer', identifier(current), method === 'brew' ? 'Homebrew' : method === 'phar' ? 'PHAR' : null,
      ...labels, finding ? advisory(finding,ja) : identifier(item.advisory)].filter(Boolean).join(' · ')
  }
  if (item.source === 'macos') {
    return ['macOS', identifier(current), '→', identifier(item.name.replace(/^macOS /,'')), ...labels].join(' · ')
  }
  const runtime = checks.runtimes.find(r => item.source === r.source && r.path === item.path)
  return [item.source === 'php' ? 'PHP' : 'Node.js', identifier(runtime?.version),
    ...labels, runtime?.end && identifier(runtime.end)].filter(Boolean).join(' · ')
}

export function agentPrompt(target: Target, checks: Checks) {
  const ja = language.code === 'ja'
  const lines = 'pkg' in target ? [dependency(target.pkg,target.risk,ja)]
    : target.rows.map(row => priority(row,checks,target.current,ja))
  const source = 'pkg' in target ? target.pkg.source : target.rows[0].source
  const feed = checks.sources.find(s => s.id === source)
  return [
    ja ? 'StackLens で次の更新候補を検出しました。安全に更新する手順を提案してください。'
      : 'StackLens flagged these updates. Please propose a safe upgrade plan.',
    '',
    ...lines.map(line => '- ' + line),
    ...(!feed?.syncedAt || feed.stale || feed.error ? [ja ? '公開データの鮮度は未確認です。' : 'Feed freshness is unverified.'] : []),
    '',
    ja ? '対象の環境・導入元・現在のバージョンを確認し、一致しない場合や対象が複数ある場合は私に確認してください。'
      : 'Check the environment, installation source and installed version. Ask me if the target differs or is ambiguous.',
    ja ? '公式情報と依存関係を確認し、影響範囲、互換性のある更新先、具体的な手順、テスト、切り戻し方法、StackLens での再確認方法を教えてください。'
      : 'Verify upstream guidance and dependencies. Include impact, a compatible target, exact steps, tests, rollback and how to rescan in StackLens.',
    ja ? '変更や更新コマンドの実行は私の承認後に進めてください。'
      : 'Wait for my approval before making changes or running update commands.',
  ].join('\n')
}

export function desktopDraft(text: string) {
  // Keep unusually large groups on the copy path. Never shorten a prompt.
  if (!text.trim() || text.length > 16384) return null
  const link = 'codex://new?prompt=' + encodeURIComponent(text)
  return link.length <= 16384 ? link : null
}
