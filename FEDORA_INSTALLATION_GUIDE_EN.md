# Goodix GF5288 (`27c6:5301`) Fingerprint Driver Installation Guide — Fedora Linux
## Complete Step-by-Step Setup Guide (Dell Inspiron 5570)

> Arabic version: [`FEDORA_INSTALLATION_GUIDE.md`](./FEDORA_INSTALLATION_GUIDE.md)

---

### 1. Sensor Overview & Technical Solution
- **Sensor:** Goodix Technology Co., Ltd. Fingerprint Reader
- **Hardware ID:** `27c6:5301`
- **Chipset:** Goodix MilanF (GF5288)
- **Laptop Tested:** Dell Inc. Inspiron 5570 (`0810` / `X06`)
- **OS Tested:** Fedora Linux 43 & Fedora Linux 45 (Workstation Edition)
- **Form Factor:** `108×88` capacitive pixel matrix integrated into the power button
- **Why it does not work out of the box on Linux:** The sensor speaks the proprietary Goodix Milan USB protocol (Interface 1) with an LFSR stream cipher and strong vertical fixed-pattern noise (FPN) that requires 2D baseline equalization before NBIS minutiae extraction. This repository provides a custom `libfprint` driver (`goodixmilan`) with a **150 ms finger settle delay** (`FINGER_SETTLE_DELAY_MS`) so partial landing frames do not cause false rejects.

---

### 2. Essential Files to Back Up
If you keep this repository cloned (or forked on GitHub), you already have everything needed to reinstall on any future Fedora release:
1. **`driver/goodixmilan.c`** — the complete custom `libfprint` driver source.
2. **`driver/libfprint-goodixmilan.patch`** — the minimal 2-line patch registering `goodixmilan` in upstream `libfprint`.
3. **`udev/99-goodix.rules` & `udev/99-goodix-wakeup.rules`** — USB permission and wakeup rules.
4. **`install.sh`** — automates the entire setup below.

---

### 3. Quick Automated Install

```bash
git clone https://github.com/abdallahashour98/dell-inspiron-5570-goodix-fingerprint-fedora.git
cd dell-inspiron-5570-goodix-fingerprint-fedora
chmod +x install.sh
./install.sh
```

Once it finishes, skip straight to [Section 5: Enroll & Verify](#5-enrolling-and-using-your-fingerprint).

---

### 4. Manual Step-by-Step Installation

#### Step 1: Update the system and install build dependencies
Open a terminal and install all required tools and development headers:

```bash
sudo dnf update -y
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
```

---

#### Step 2: Prepare the custom `libfprint` source
From inside this repository folder:

```bash
git clone --depth 1 https://gitlab.freedesktop.org/libfprint/libfprint.git libfprint-src
cp driver/goodixmilan.c libfprint-src/libfprint/drivers/goodixmilan.c
git -C libfprint-src apply ../driver/libfprint-goodixmilan.patch
```

> **Note:** If you prefer applying the patch manually instead of using `git apply`:
> 1. Copy `driver/goodixmilan.c` to `libfprint-src/libfprint/drivers/goodixmilan.c`.
> 2. Add `'goodixmilan': {},` to `drivers_info` in `libfprint-src/meson.build` (around line 144).
> 3. Add `'goodixmilan' : files('drivers/goodixmilan.c'),` to `driver_sources` in `libfprint-src/libfprint/meson.build` (around line 137).

---

#### Step 3: Build and install the driver

```bash
cd libfprint-src

# 1. Configure Meson for Fedora 64-bit libraries
meson setup build --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false

# If the build directory already exists and you want to reconfigure cleanly (e.g. after a Fedora upgrade):
# meson setup build --wipe --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false

# 2. Compile
ninja -C build

# 3. Install into /usr/lib64 and restore SELinux context
sudo ninja -C build install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo ldconfig

cd ..
```

---

#### Step 4: Configure USB permissions and wakeup (`udev` rules)

Copy the included rules (or create them manually):

```bash
sudo cp udev/99-goodix.rules /etc/udev/rules.d/99-goodix.rules
sudo cp udev/99-goodix-wakeup.rules /etc/udev/rules.d/99-goodix-wakeup.rules
sudo udevadm control --reload
sudo udevadm trigger
```

What these files contain:
- `/etc/udev/rules.d/99-goodix.rules`:
  ```udev
  SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", MODE="0666"
  ```
- `/etc/udev/rules.d/99-goodix-wakeup.rules`:
  ```udev
  SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", ATTR{power/wakeup}="enabled"
  ```

---

#### Step 5: Enable fingerprint authentication in Fedora (`authselect` / PAM)

```bash
sudo authselect enable-feature with-fingerprint
sudo authselect apply-changes
sudo systemctl enable --now fprintd
sudo systemctl restart fprintd
```

---

### 5. Enrolling and Using Your Fingerprint

#### 1. Check detected device and existing prints:
```bash
fprintd-list "$USER"
```

#### 2. (Optional) Remove old or corrupted fingerprints:
```bash
fprintd-delete "$USER"
```

#### 3. Enroll a new fingerprint:
```bash
fprintd-enroll
```
**Enrollment tips:**
- The sensor asks for roughly 5 touches.
- **Place your finger firmly**, hold briefly, then lift it completely when prompted (the driver explicitly waits for finger lift between samples).
- Slightly rotate or shift your finger angle on each touch (left, right, center, top) to improve recognition from any angle.

#### 4. Verify your fingerprint:
```bash
fprintd-verify
```
Expected output:
```text
Verify result: verify-match (done)
```

---

### 6. Power Button Behavior & Where Fingerprint Works

1. **Unlocking from a blanked screen:**
   - The sensor is built directly into the power button.
   - When the display is fully blanked (power save), GNOME pauses PAM fingerprint polling until the screen wakes.
   - Press the power button physically with your enrolled finger: ACPI wakes the screen immediately, and the fingerprint unlocks your session right away without typing your password.

2. **Enabled automatically across Fedora:**
   - Lock screen
   - GDM login screen
   - `sudo` commands in the terminal
   - Polkit privilege prompts (software installation, system settings)

---

### 7. Tuning the Read Delay (`FINGER_SETTLE_DELAY_MS`)

If verification occasionally rejects because the frame is captured too early while your finger is still landing, you can adjust `FINGER_SETTLE_DELAY_MS` in [`driver/goodixmilan.c`](./driver/goodixmilan.c) (default: **`150`** ms; try `200`–`250` ms for slower presses or `100` ms for faster taps):

```bash
cp driver/goodixmilan.c libfprint-src/libfprint/drivers/goodixmilan.c
ninja -C libfprint-src/build
sudo ninja -C libfprint-src/build install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo systemctl restart fprintd
```

---

### 8. Troubleshooting & Fedora Updates

- **Watch live sensor logs and touch metrics (`mean`, `std`, `diff`):**
  ```bash
  journalctl -u fprintd -f
  ```
- **Restart the service if it stops responding:**
  ```bash
  sudo systemctl restart fprintd
  ```
- **Confirm the hardware is visible on USB:**
  ```bash
  lsusb -d 27c6:5301
  ```
  Expected output:
  `Bus ... Device ...: ID 27c6:5301 Shenzhen Goodix Technology Co.,Ltd. Fingerprint Reader`
- **Fingerprint disappeared after a `dnf update` or Fedora version upgrade (e.g., Fedora 43 → 45):**
  Updating the official `libfprint` RPM overwrites `/usr/lib64/libfprint-2.so.2.0.0` with the stock library (which does not include `goodixmilan`), causing `fprintd-list "$USER"` to say `No devices available`. Your enrolled prints under `/var/lib/fprint/` are still safe.
  To restore it cleanly (and also refresh Meson if Python was upgraded):
  ```bash
  cd dell-inspiron-5570-goodix-fingerprint-fedora
  meson setup libfprint-src/build libfprint-src --wipe \
    --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false
  ninja -C libfprint-src/build
  sudo ninja -C libfprint-src/build install
  sudo restorecon -v /usr/lib64/libfprint-2.so*
  sudo systemctl restart fprintd
  ```
- **Optional — prevent `dnf` from overwriting `libfprint` automatically:**
  ```bash
  echo "excludepkgs=libfprint" | sudo tee -a /etc/dnf/dnf.conf
  ```
  *(Remember to temporarily remove this line before major Fedora release upgrades, then rebuild afterward.)*
