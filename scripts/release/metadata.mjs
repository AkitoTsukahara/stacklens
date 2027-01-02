import { readFileSync } from 'node:fs'

export const repository = 'AkitoTsukahara/stacklens'
export const architectures = ['arm64', 'x86_64']

export function versionOf(manifest) {
  const version = manifest.match(/^version = "([0-9]+\.[0-9]+\.[0-9]+)"$/m)?.[1]
  if (!version || version.split('.').some(n => String(Number(n)) !== n)) {
    throw Error('Expected a stable package version')
  }
  return version
}

export const version = versionOf(readFileSync(new URL('../../web/Cargo.toml', import.meta.url), 'utf8'))
export const archive = (arch, v = version) => `stacklens-${v}-macos-${arch}.tar.gz`

export function parseChecksums(text, v = version) {
  if (versionOf(`version = "${v}"`) !== v) throw Error('Invalid version')
  const hashes = {}
  for (const line of text.trimEnd().split('\n')) {
    const [, hash, file] = line.match(/^([a-f0-9]{64})  (\S+)$/) ?? []
    const arch = architectures.find(cpu => archive(cpu, v) === file)
    if (!arch || hashes[arch]) throw Error('Unexpected or duplicate checksum')
    hashes[arch] = hash
  }
  if (!hashes.arm64 || !hashes.x86_64 || hashes.arm64 === hashes.x86_64) {
    throw Error('Expected two distinct CPU archives')
  }
  return hashes
}

export function formula(checksums, v = version) {
  const hashes = parseChecksums(checksums, v)
  const download = arch => `url "https://github.com/${repository}/releases/download/v${v}/${archive(arch, v)}"
    sha256 "${hashes[arch]}"`

  return `class Stacklens < Formula
  desc "Local software inventory and vulnerability dashboard for developers"
  homepage "https://github.com/${repository}"
  version "${v}"
  license "MIT"

  if Hardware::CPU.arm?
    ${download('arm64')}
  else
    ${download('x86_64')}
  end

  depends_on macos: :sequoia

  def install
    libexec.install Dir["*"]
    bin.install_symlink libexec/"stacklens"
  end

  def caveats
    <<~EOS
      macOS 15 or 26. Run stacklens in Terminal and open http://127.0.0.1:8000/.
      Stop with Ctrl+C before upgrading. Data stays in ~/Library/Application Support/StackLens.
      Ad hoc signed, without Apple notarization. If blocked, keep system protections enabled.
    EOS
  end

  test do
    assert_match "StackLens #{version} ", shell_output("#{bin}/stacklens --version")
  end
end
`
}

if (import.meta.main) {
  const [, , command, path, v] = process.argv
  if (command === 'version') console.log(version)
  else if (command === 'formula') process.stdout.write(formula(readFileSync(path, 'utf8'), v))
  else throw Error('Expected version or formula SHA256SUMS [version]')
}
