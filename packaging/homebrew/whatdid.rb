# Template Homebrew formula for whatdid.
# Replace REPLACE_WITH_RELEASE_TAG and REPLACE_WITH_SHA256_* on first public release.
class Whatdid < Formula
  desc "DevTools for your terminal. Understand what happens when you run a command"
  homepage "https://github.com/whatdid-dev/whatdid"
  version "0.9.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/whatdid-dev/whatdid/releases/download/v#{version}/whatdid-aarch64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_MACOS_ARM64"
    else
      url "https://github.com/whatdid-dev/whatdid/releases/download/v#{version}/whatdid-x86_64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_MACOS_X86_64"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/whatdid-dev/whatdid/releases/download/v#{version}/whatdid-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "REPLACE_WITH_SHA256_LINUX_ARM64"
    else
      url "https://github.com/whatdid-dev/whatdid/releases/download/v#{version}/whatdid-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "REPLACE_WITH_SHA256_LINUX_X86_64"
    end
  end

  def install
    bin.install "whatdid"
  end

  test do
    assert_match "whatdid", shell_output("#{bin}/whatdid --version")
    assert_match "exit_code", shell_output("#{bin}/whatdid --json -- true")
  end
end
