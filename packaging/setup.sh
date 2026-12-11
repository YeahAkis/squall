#!/usr/bin/env bash
set -euo pipefail

nfpm_version=2.49.1
appimagetool_version=1.9.1

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends build-essential ca-certificates curl file desktop-file-utils

if ! command -v cargo > /dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi

curl -sSfL -o /tmp/nfpm.deb "https://github.com/goreleaser/nfpm/releases/download/v$nfpm_version/nfpm_${nfpm_version}_amd64.deb"
apt-get install -y /tmp/nfpm.deb

curl -sSfL -o /usr/local/bin/appimagetool "https://github.com/AppImage/appimagetool/releases/download/$appimagetool_version/appimagetool-x86_64.AppImage"
chmod +x /usr/local/bin/appimagetool
