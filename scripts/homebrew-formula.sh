#!/bin/sh
# Render the tap formula from the exact source archive uploaded to the release.
set -eu

if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
    echo "Usage: $0 vMAJOR.MINOR.PATCH <release-source.tar.gz> [bottle-dir]" >&2
    exit 1
fi

tag=$1
archive=$2
invalid_tag() {
    echo "Expected a stable release tag (vMAJOR.MINOR.PATCH): $tag" >&2
    exit 1
}
case $tag in
    *[!v0-9.]*) invalid_tag ;;
esac
printf '%s\n' "$tag" | grep -Eq '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' || invalid_tag
version=${tag#v}
manifest=$(tar -xOzf "$archive" "rhq-$version/Cargo.toml")
package_version=$(printf '%s\n' "$manifest" | awk -F '"' '/^version = "/ { print $2; exit }')
if [ "$package_version" != "$version" ]; then
    echo "Expected Cargo.toml version $version, got '$package_version'" >&2
    exit 1
fi
checksum=$(shasum -a 256 < "$archive")
checksum=${checksum%% *}

bottle=
if [ "$#" -eq 3 ]; then
    bottle="
  bottle do
    root_url \"https://github.com/mkusaka/rhq/releases/download/$tag\""
    for platform in arm64_tahoe arm64_sequoia; do
        file="$3/rhq-$version.$platform.bottle.tar.gz"
        [ -f "$file" ] || { echo "Missing bottle: $file" >&2; exit 1; }
        sum=$(shasum -a 256 < "$file")
        # The padding aligns digests the way `brew style` expects.
        line=$(printf '    sha256 cellar: :any_skip_relocation, %-14s "%s"' "$platform:" "${sum%% *}")
        bottle="$bottle
$line"
    done
    bottle="$bottle
  end
"
fi

cat <<EOF
class Rhq < Formula
  desc "Clone and find Git repositories in a ghq-compatible directory tree"
  homepage "https://github.com/mkusaka/rhq"
  url "https://github.com/mkusaka/rhq/releases/download/$tag/rhq-$version.tar.gz"
  version "$version"
  sha256 "$checksum"
  license "MIT"
$bottle
  depends_on "rust" => :build

  uses_from_macos "git"

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    ENV["RHQ_ROOT"] = testpath.to_s
    system "git", "init", "-q", "example.com/owner/project"
    assert_equal "example.com/owner/project", shell_output("#{bin}/rhq list").strip
  end
end
EOF
