#!/usr/bin/env bash
# Build and package hwinfo as a .deb for Debian/Ubuntu
set -euo pipefail

PKG_NAME="hwinfo"
VERSION="${1:-0.1.0}"
ARCH="amd64"
BUILD_DIR="target/release"
DEB_DIR="target/deb/${PKG_NAME}_${VERSION}_${ARCH}"

echo "==> Building release binary..."
cargo build --release --bin hwinfo --bin hwinfo-gui

echo "==> Assembling .deb structure..."
rm -rf "target/deb"
mkdir -p "${DEB_DIR}/DEBIAN"
mkdir -p "${DEB_DIR}/usr/bin"
mkdir -p "${DEB_DIR}/usr/share/doc/${PKG_NAME}"
mkdir -p "${DEB_DIR}/usr/share/man/man1"

cp "${BUILD_DIR}/hwinfo"    "${DEB_DIR}/usr/bin/hwinfo"
cp "${BUILD_DIR}/hwinfo-gui" "${DEB_DIR}/usr/bin/hwinfo-gui"
chmod 755 "${DEB_DIR}/usr/bin/hwinfo" "${DEB_DIR}/usr/bin/hwinfo-gui"

cat > "${DEB_DIR}/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: libfontconfig1, libxcb-render0, libxcb-shape0, libxcb-xfixes0
Maintainer: hwinfo contributors
Homepage: https://github.com/hwinfo/hwinfo
Description: Cross-platform hardware information and sensor monitoring
 hwinfo collects and displays CPU, memory, storage, GPU, network,
 and sensor data on Linux and Windows systems. Includes CLI and GUI.
EOF

cat > "${DEB_DIR}/DEBIAN/postinst" <<'POSTINST'
#!/bin/bash
set -e
if command -v update-desktop-file >/dev/null 2>&1; then
    update-desktop-file /usr/share/applications/hwinfo.desktop 2>/dev/null || true
fi
POSTINST
chmod 755 "${DEB_DIR}/DEBIAN/postinst"

# Generate 3-line changelog (dpkg-genchanges requires it)
cat > "${DEB_DIR}/usr/share/doc/${PKG_NAME}/changelog" <<EOF
${PKG_NAME} (${VERSION}) unstable; urgency=low

  * Initial release.

 -- hwinfo contributors <noreply@example.com>  $(date -R)
EOF
gzip -9 -n "${DEB_DIR}/usr/share/doc/${PKG_NAME}/changelog"

echo "==> Building .deb..."
dpkg-deb --root-owner-group --build "${DEB_DIR}"
echo "==> Done: target/deb/${PKG_NAME}_${VERSION}_${ARCH}.deb"
