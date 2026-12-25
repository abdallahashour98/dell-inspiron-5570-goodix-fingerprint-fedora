# دليل تثبيت وتشغيل مستشعر بصمة Goodix GF5288 (`27c6:5301`) على فيدورا (Fedora Linux)
## من الألف إلى الياء — Dell Inspiron 5570

> النسخة الإنجليزية: [`FEDORA_INSTALLATION_GUIDE_EN.md`](./FEDORA_INSTALLATION_GUIDE_EN.md)

---

### 1. نبذة عن المستشعر والحل التقني
- **نوع المستشعر:** Goodix Technology Co., Ltd. Fingerprint Reader
- **معرّف الجهاز (Hardware ID):** `27c6:5301`
- **الشريحة (Chipset):** Goodix MilanF (GF5288)
- **اللابتوب المُختبر:** Dell Inc. Inspiron 5570 (`0810` / `X06`)
- **أنظمة فيدورا المُختبرة:** Fedora Linux 43 و Fedora Linux 45 (Workstation Edition)
- **التصميم:** مصفوفة سعوية (Capacitive Matrix) بحجم `108×88` بكسل مدمجة داخل زر التشغيل (Power Button).
- **سبب عدم دعمه افتراضياً في لينكس:** الجهاز يستخدم بروتوكول Goodix Milan عبر منفذ USB (Interface 1) مع تشفير تدفقي (LFSR Stream Cipher) وضجيج عمودي عالي (Fixed Pattern Noise) يحتاج معايرة ثنائية الأبعاد (2D Baseline Equalization) لكشف البصمة بدقة. هذا المستودع يوفر تعريف `libfprint` مخصّص (`goodixmilan`) مع **تأخير استقرار 150 مللي ثانية** (`FINGER_SETTLE_DELAY_MS`) لتقليل القراءات الخاطئة عند بداية لمس الإصبع.

---

### 2. الملفات الأساسية داخل المستودع
1. **`driver/goodixmilan.c`** — الكود المصدري الكامل للتعريف المخصّص.
2. **`driver/libfprint-goodixmilan.patch`** — الباتش المختصر (سطرين) لتسجيل التعريف داخل `libfprint` الرسمي.
3. **`udev/99-goodix.rules` و `udev/99-goodix-wakeup.rules`** — قواعد صلاحيات USB وإيقاظ الجهاز.
4. **`install.sh`** — سكربت يختصر كل خطوات التثبيت في أمر واحد.

---

### 3. التثبيت السريع (أمر واحد)

```bash
git clone https://github.com/abdallahashour98/dell-inspiron-5570-goodix-fingerprint-fedora.git
cd dell-inspiron-5570-goodix-fingerprint-fedora
chmod +x install.sh
./install.sh
```

بعد الانتهاء، انتقل مباشرةً إلى [القسم 5: تسجيل واستخدام البصمة](#5-تسجيل-واستخدام-البصمة-enroll--verify).

---

### 4. خطوات التثبيت اليدوي (خطوة بخطوة)

#### الخطوة 1: تحديث النظام وتثبيت حزم التطوير والتبعيات
افتح الطرفية (Terminal) ونفّذ الأمر التالي:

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

#### الخطوة 2: تجهيز كود `libfprint` المخصص

من داخل مجلد المستودع:
```bash
git clone --depth 1 https://gitlab.freedesktop.org/libfprint/libfprint.git libfprint-src
cp driver/goodixmilan.c libfprint-src/libfprint/drivers/goodixmilan.c
git -C libfprint-src apply ../driver/libfprint-goodixmilan.patch
```

> **ملاحظة:** إذا أردت تطبيق الباتش يدوياً (أو تغيّرت أرقام السطور مستقبلاً في `libfprint` الرسمي):
> 1. انسخ `driver/goodixmilan.c` إلى `libfprint-src/libfprint/drivers/goodixmilan.c`.
> 2. أضف السطر `'goodixmilan': {},` داخل `libfprint-src/meson.build` في مصفوفة `drivers_info` (حوالي سطر 144).
> 3. أضف السطر `'goodixmilan' : files('drivers/goodixmilan.c'),` داخل `libfprint-src/libfprint/meson.build` في مصفوفة `driver_sources` (حوالي سطر 137).

---

#### الخطوة 3: بناء وتثبيت التعريف (Build & Install)

```bash
cd libfprint-src

# 1. تهيئة مسار البناء لمكتبات فيدورا 64-بت
meson setup build --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false

# في حال كان مجلد build موجوداً مسبقاً وأردت إعادة تهيئته (مثلاً بعد ترقية فيدورا):
# meson setup build --wipe --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false

# 2. ترجمة الكود (Compile)
ninja -C build

# 3. تثبيت المكتبة وتحديث صلاحية SELinux والـ linker cache
sudo ninja -C build install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo ldconfig

cd ..
```

---

#### الخطوة 4: ضبط صلاحيات USB وقواعد `udev`

انسخ القواعد المرفقة في المستودع وفعّلها:

```bash
sudo cp udev/99-goodix.rules /etc/udev/rules.d/99-goodix.rules
sudo cp udev/99-goodix-wakeup.rules /etc/udev/rules.d/99-goodix-wakeup.rules
sudo udevadm control --reload
sudo udevadm trigger
```

محتوى الملفين:
- `/etc/udev/rules.d/99-goodix.rules`:
  ```udev
  SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", MODE="0666"
  ```
- `/etc/udev/rules.d/99-goodix-wakeup.rules`:
  ```udev
  SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", ATTR{power/wakeup}="enabled"
  ```

---

#### الخطوة 5: تفعيل تسجيل الدخول بالبصمة في فيدورا (`authselect` / PAM)

```bash
sudo authselect enable-feature with-fingerprint
sudo authselect apply-changes
sudo systemctl enable --now fprintd
sudo systemctl restart fprintd
```

---

### 5. تسجيل واستخدام البصمة (Enroll & Verify)

#### 1. التأكد من تعرّف النظام على المستشعر والبصمات المسجّلة:
```bash
fprintd-list "$USER"
```

#### 2. (اختياري) مسح أي بصمات قديمة:
```bash
fprintd-delete "$USER"
```

#### 3. تسجيل بصمة جديدة (Enrollment):
```bash
fprintd-enroll
```
💡 **نصائح هامة أثناء التسجيل:**
- النظام يطلب منك لمس المستشعر حوالي 5 مرات.
- **ضع إصبعك بثبات** ثم ارفعه عندما يطلب منك (التعريف مبرمج لينتظر رفع إصبعك تماماً قبل بدء المحاولة التالية).
- في كل محاولة، حرّك إصبعك زاوية خفيفة (يمين/يسار/أعلى) حتى تغطي البصمة من عدة جهات لضمان فتح سريع من أي زاوية.

#### 4. التحقق من البصمة (Verification):
```bash
fprintd-verify
```
سيظهر لك:
```text
Verify result: verify-match (done)
```

---

### 6. ملاحظات هامة حول طبيعة الجهاز وزر التشغيل (Power Button)

1. **الفتح عند إطفاء الشاشة (Blanked / Lock Screen):**
   - المستشعر مدمج فعلياً في زر الباور.
   - عندما تكون الشاشة مطفأة بالكامل (Black Screen)، يدخل سطح المكتب جنوم (GNOME) في وضع حفظ الطاقة ويوقف مؤقتاً استقبال مدخلات PAM للبصمة.
   - **طريقة الفتح بلمسة واحدة:** اضغط على زر الباور (ضغطة فيزيائية) بنفس إصبعك المسجّل:
     - الضغطة توقظ الشاشة فوراً عبر ACPI.
     - في نفس اللحظة تقريباً يقرأ المستشعر بصمتك ويفتح سطح المكتب دون إدخال كلمة المرور.

2. **الاستخدامات المفعّلة تلقائياً للبصمة:**
   - شاشة القفل (Lock Screen).
   - تسجيل الدخول عند بدء التشغيل (GDM Login).
   - استخدام `sudo` في الطرفية.
   - نوافذ الصلاحيات الإدارية (Polkit) لتثبيت البرامج أو تعديل الإعدادات.

---

### 7. تعديل سرعة قراءة البصمة (`FINGER_SETTLE_DELAY_MS`)

إذا شعرت أن القراءة تلتقط الفريم بسرعة زائدة قبل أن يستقر إصبعك، عدّل قيمة `FINGER_SETTLE_DELAY_MS` في [`driver/goodixmilan.c`](./driver/goodixmilan.c) (الافتراضي: **`150`** مللي ثانية؛ يمكن تجربتها بين `100` و`250`)، ثم أعد البناء والتثبيت:

```bash
cp driver/goodixmilan.c libfprint-src/libfprint/drivers/goodixmilan.c
ninja -C libfprint-src/build
sudo ninja -C libfprint-src/build install
sudo restorecon -v /usr/lib64/libfprint-2.so*
sudo systemctl restart fprintd
```

---

### 8. استكشاف الأخطاء وإصلاحها وتحديثات فيدورا

- **لمتابعة لوج المستشعر والقيم لحظياً (`mean`, `std`, `diff`):**
  ```bash
  journalctl -u fprintd -f
  ```
- **ملاحظة لمعايرة أجهزة أخرى من نفس الموديل:**
  لو لم يكتشف التعريف اللمس على جهاز آخر بنفس الشريحة `27c6:5301`، راجع قيم `mean` و`std` في `journalctl -u fprintd -f` وعدّل الشرط `mean < 2280.0 && std_dev >= 65.0` في `driver/goodixmilan.c`.
- **إذا توقفت الخدمة أو لم تستجب:**
  ```bash
  sudo systemctl restart fprintd
  ```
- **للتأكد من أن النظام يتعرف على القطعة عبر USB:**
  ```bash
  lsusb -d 27c6:5301
  ```
  يجب أن يظهر:
  `Bus ... Device ...: ID 27c6:5301 Shenzhen Goodix Technology Co.,Ltd. Fingerprint Reader`
- **إذا اختفت البصمة بعد تحديث `dnf` أو ترقية إصدار فيدورا (مثل 43 ← 45):**
  تحديث حزمة `libfprint` الرسمية يستبدل `/usr/lib64/libfprint-2.so.2.0.0` بالنسخة الأصلية التي لا تحتوي على `goodixmilan`، فتظهر رسالة `No devices available` (مع بقاء بصماتك محفوظة في `/var/lib/fprint/`).
  الحل:
  ```bash
  cd dell-inspiron-5570-goodix-fingerprint-fedora
  meson setup libfprint-src/build libfprint-src --wipe \
    --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false
  ninja -C libfprint-src/build
  sudo ninja -C libfprint-src/build install
  sudo restorecon -v /usr/lib64/libfprint-2.so*
  sudo systemctl restart fprintd
  ```
- **(اختياري) منع `dnf` من استبدال `libfprint` تلقائياً:**
  ```bash
  echo "excludepkgs=libfprint" | sudo tee -a /etc/dnf/dnf.conf
  ```
  *(تذكّر إزالة السطر مؤقتاً عند الترقية لإصدار فيدورا رئيسي جديد ثم إعادة البناء بعد الترقية.)*
