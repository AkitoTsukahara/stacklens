class Stacklens < Formula
  desc "Local software inventory and vulnerability dashboard for developers"
  homepage "https://github.com/AkitoTsukahara/stacklens"
  url "https://github.com/AkitoTsukahara/stacklens/archive/refs/tags/v0.1.7.tar.gz"
  sha256 "616821a0d67f3503b51c6efd96e4bb3f5d5a92ef238d650df98f87583798bc54"
  license "MIT"

  depends_on "node" => :build
  depends_on "rust" => :build
  depends_on macos: :sequoia

  def fetch
    cd "web" do
      system "cargo", "fetch", *std_cargo_fetch_args
      system "npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"
    end
  end

  def install
    cd "web" do
      system "npm", "run", "build"
      system "cargo", "install", *std_cargo_args(root: libexec)
    end
    mv libexec/"bin/stacklens", libexec/"bin/server"
    # The launcher verifies the server on Intel as well as on Apple Silicon.
    system "codesign", "--force", "--sign", "-", "--identifier", "dev.stacklens.server", libexec/"bin/server"
    (libexec/"resources/views").install "web/resources/views/app.html"
    (libexec/"public").install "web/public/build"
    libexec.install "scripts/release/stacklens"
    (libexec/"VERSION").write "StackLens #{version} #{Hardware::CPU.arch} source\n"
    (libexec/"licenses").mkpath
    cpu = Hardware::CPU.arm? ? "aarch64" : "x86_64"
    system "node", "scripts/release/notices.mjs", libexec/"licenses", "#{cpu}-apple-darwin"
    bin.install_symlink libexec/"stacklens"
  end

  test do
    assert_match "StackLens #{version} ", shell_output("#{bin}/stacklens --version")
    pid = spawn bin/"stacklens", out: "server.log", err: [:child, :out]
    begin
      output = shell_output("curl -fsS --retry 5 --retry-connrefused http://127.0.0.1:8000/")
      assert_match "Dashboard", output
      assert_path_exists testpath/"Library/Application Support/StackLens/storage/stacklens.sqlite"
    ensure
      Process.kill("TERM", pid)
      Process.wait(pid)
    end
  end
end
