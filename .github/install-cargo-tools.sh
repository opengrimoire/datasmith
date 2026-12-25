#!/bin/sh
# Installs the released programs for the license and audit checks, pinned by hash.
set -eu
folder=$(mktemp -d)
cd "$folder"
fetch() {
  curl --silent --show-error --fail --location --output "$2" "https://github.com/$1/$2"
  echo "$3  $2" | sha256sum --check --quiet
  tar --extract --gzip --strip-components 1 --file "$2"
}
fetch EmbarkStudios/cargo-deny/releases/download/0.22.3 \
  cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz \
  f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c
fetch rustsec/rustsec/releases/download/cargo-audit%2Fv0.23.0 \
  cargo-audit-x86_64-unknown-linux-musl-v0.23.0.tgz \
  4f01c74ed84b2dffd0b1d37012a62cdf2a92c96e25bdf8eec7fcc0d4d3eb7811
install -m 755 cargo-deny cargo-audit "$HOME/.cargo/bin/"
