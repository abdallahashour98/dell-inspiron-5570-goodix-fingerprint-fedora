# Dell Inspiron 5570 — Goodix Fingerprint Driver (`27c6:5301`) for Fedora Linux

Custom `libfprint` driver (`goodixmilan`), udev rules, reverse-engineering documentation, and research tools to enable the **Goodix GF5288 (MilanF, USB ID `27c6:5301`)** fingerprint sensor embedded in the power button of the **Dell Inspiron 5570** on **Fedora Linux**.

> **Tested on:** Fedora Linux 43 & Fedora Linux 45 (Workstation Edition)
> **Hardware:** Dell Inc. Inspiron 5570 (`0810` / `X06`), Goodix GF5288 `27c6:5301` (`108×88` capacitive matrix, LFSR-scrambled USB CDC/bulk stream)

> **بالعربي:** تعريف `libfprint` مخصّص لتشغيل مستشعر بصمة **Goodix GF5288 (`27c6:5301`)** المدمج في زر التشغيل على لابتوب **Dell Inspiron 5570** على نظام **فيدورا لينكس** (مُجرّب على Fedora 43 و45)، مع قواعد `udev` وسكربت تثبيت مباشر وأدوات التطوير والهندسة العكسية. الدليل العربي الكامل موجود في [`FEDORA_INSTALLATION_GUIDE.md`](./FEDORA_INSTALLATION_GUIDE.md).

---

## Repository Structure

```text
├── driver/
│   ├── goodixmilan.c                # Custom libfprint driver (includes 150ms finger settle delay)
│   └── libfprint-goodixmilan.patch  # Minimal 2-line patch for upstream libfprint meson.build files
├── udev/
│   ├── 99-goodix.rules              # USB permissions for 27c6:5301
│   └── 99-goodix-wakeup.rules       # Enables USB power/wakeup on the sensor
├── docs/
│   ├── MECHANICS.md                 # Reverse-engineered USB protocol mechanics & constants
│   └── mechanics.json               # Machine-readable protocol specification
├── tools/
│   ├── goodix_poc.py                # Linux pyusb proof-of-concept script
│   ├── live_capture.py              # Live frame capture & image generation tool
│   ├── gui_server.py                # Local web-based visual enrollment studio
│   └── workbench/                   # Rust/egui offline USB protocol workbench source
├── install.sh                       # One-command Fedora installer
├── FEDORA_INSTALLATION_GUIDE.md     # Detailed Arabic installation guide
└── README.md
```

---

## Quick Install (Fedora)

```bash
git clone https://github.com/abdallahashour98/dell-inspiron-5570-goodix-fingerprint-fedora.git
cd dell-inspiron-5570-goodix-fingerprint-fedora
chmod +x install.sh
./install.sh
```

Then enroll or verify your fingerprint:

```bash
fprintd-list "$USER"
fprintd-enroll        # Press & lift ~5 times from slightly different angles
fprintd-verify
```

> **Note on power-button wakeup:** When the screen is blanked, pressing the power button physically wakes the screen via ACPI and lets you unlock right away with the same finger.

---

## Key Features of `goodixmilan.c`

- Full MilanF (`0x2202`) initialization sequence and 256-byte hardware configuration upload.
- LFSR stream cipher descrambling and 12-bit pixel unpacking (`108×88`).
- 2D baseline equalization (row/column fixed-pattern noise removal) and `2×` bilinear upscaling (`216×176`) for reliable NBIS minutiae extraction.
- **Finger settle delay (`FINGER_SETTLE_DELAY_MS = 150`):** Waits 150 ms after initial touch detection before capturing the final frame so partial landing frames do not cause false rejects, while falling back to the initial frame on very quick taps.
- Clean finger-lift detection during `AWAIT_FINGER_OFF` with a 5 s fallback timeout.

### Tuning the Read Delay

If reads feel too fast or too slow on your finger, adjust `FINGER_SETTLE_DELAY_MS` in [`driver/goodixmilan.c`](./driver/goodixmilan.c) (default `150` ms), then rebuild and reinstall:

```bash
cp driver/goodixmilan.c libfprint-src/libfprint/drivers/goodixmilan.c
ninja -C libfprint-src/build
sudo ninja -C libfprint-src/build install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo systemctl restart fprintd
```

---

## After a Fedora System Upgrade / `libfprint` Update

When `dnf upgrade` updates the official `libfprint` package (or when upgrading Fedora versions, e.g. Fedora 43 → 45), `/usr/lib64/libfprint-2.so.2.0.0` gets overwritten by the stock library and `fprintd-list "$USER"` will report `No devices available`.

To restore it quickly (rebuilding against the new Fedora toolchain):

```bash
meson setup libfprint-src/build libfprint-src --wipe \
  --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false
ninja -C libfprint-src/build
sudo ninja -C libfprint-src/build install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo systemctl restart fprintd
```

Your existing enrolled prints under `/var/lib/fprint/` are preserved across reinstalls.

---

## Troubleshooting

- Verify the sensor is visible on USB:
  ```bash
  lsusb -d 27c6:5301
  ```
- Inspect live touch metrics (`mean`, `std`, `diff`):
  ```bash
  journalctl -u fprintd -f
  ```
- Check `authselect` has fingerprint enabled:
  ```bash
  authselect current
  ```

---

## Disclaimer & Contributing

This is an independent, reverse-engineered community driver built for the Dell Inspiron 5570 (`27c6:5301`). Contributions, tuning improvements, and upstream `libfprint` integration help are welcome — see [`docs/MECHANICS.md`](./docs/MECHANICS.md) and [`tools/`](./tools/).

License: `goodixmilan.c` is licensed under **LGPL-2.1-or-later** to match `libfprint`.
