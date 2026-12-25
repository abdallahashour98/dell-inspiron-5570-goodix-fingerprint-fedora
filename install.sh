#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LIBFPRINT_DIR="${LIBFPRINT_DIR:-$REPO_DIR/libfprint-src}"

echo "==> [1/6] Installing Fedora build dependencies..."
sudo dnf install -y \
  git \
  gcc \
  gcc-c++ \
  meson \
  ninja-build \
  glib2-devel \
  libusb1-devel \
  libgusb-devel \
  pixman-devel \
  nss-devel \
  libgudev-devel \
  systemd-devel \
  polkit-devel \
  cairo-devel \
  gobject-introspection-devel \
  fprintd \
  fprintd-pam \
  authselect

echo "==> [2/6] Preparing upstream libfprint source..."
if [ ! -d "$LIBFPRINT_DIR/.git" ]; then
  git clone --depth 1 https://gitlab.freedesktop.org/libfprint/libfprint.git "$LIBFPRINT_DIR"
fi

echo "==> [3/6] Installing goodixmilan driver and patch..."
cp "$REPO_DIR/driver/goodixmilan.c" "$LIBFPRINT_DIR/libfprint/drivers/goodixmilan.c"
if ! grep -q "'goodixmilan'" "$LIBFPRINT_DIR/meson.build"; then
  git -C "$LIBFPRINT_DIR" apply "$REPO_DIR/driver/libfprint-goodixmilan.patch"
else
  echo "    (meson.build already patched, skipping)"
fi

echo "==> [4/6] Building and installing custom libfprint..."
if [ -d "$LIBFPRINT_DIR/build" ]; then
  meson setup "$LIBFPRINT_DIR/build" "$LIBFPRINT_DIR" --wipe \
    --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false
else
  meson setup "$LIBFPRINT_DIR/build" "$LIBFPRINT_DIR" \
    --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false
fi
ninja -C "$LIBFPRINT_DIR/build"
sudo ninja -C "$LIBFPRINT_DIR/build" install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo ldconfig

echo "==> [5/6] Installing udev rules..."
sudo cp "$REPO_DIR/udev/99-goodix.rules" /etc/udev/rules.d/99-goodix.rules
sudo cp "$REPO_DIR/udev/99-goodix-wakeup.rules" /etc/udev/rules.d/99-goodix-wakeup.rules
sudo udevadm control --reload
sudo udevadm trigger

echo "==> [6/6] Enabling fingerprint authentication in authselect and restarting fprintd..."
sudo authselect enable-feature with-fingerprint
sudo authselect apply-changes
sudo systemctl enable --now fprintd
sudo systemctl restart fprintd

echo ""
echo "Done! Verify with:"
echo "  fprintd-list \$USER"
echo "  fprintd-enroll      # if no fingers are enrolled yet"
echo "  fprintd-verify"
