#!/usr/bin/env bash
set -euo pipefail

nfpm_version=2.49.1
appimagetool_version=1.9.1
nfpm_sha256=65301f32927ede1d1337bd38bcdb79844a9dbbf91c7642edc3fe0e1f19e29e0c
appimagetool_sha256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends build-essential ca-certificates curl file desktop-file-utils

if ! command -v cargo > /dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi

curl -sSfL -o /tmp/nfpm.deb "https://github.com/goreleaser/nfpm/releases/download/v$nfpm_version/nfpm_${nfpm_version}_amd64.deb"
echo "$nfpm_sha256  /tmp/nfpm.deb" | sha256sum -c -
apt-get install -y /tmp/nfpm.deb

curl -sSfL -o /usr/local/bin/appimagetool "https://github.com/AppImage/appimagetool/releases/download/$appimagetool_version/appimagetool-x86_64.AppImage"
echo "$appimagetool_sha256  /usr/local/bin/appimagetool" | sha256sum -c -
chmod +x /usr/local/bin/appimagetool
