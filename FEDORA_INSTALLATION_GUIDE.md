# دليل تثبيت وتشغيل مستشعر بصمة Goodix GF5288 (27c6:5301) على فيدورا (Fedora Linux)
## من الألف إلى الياء (Comprehensive Reinstallation Guide)

---

### 1. نبذة عن المستشعر والحل التقني
- **نوع المستشعر:** Goodix Technology Co., Ltd. Fingerprint Reader.
- **معرّف الجهاز (Hardware ID):** `27c6:5301`
- **الشريحة (Chipset):** Goodix MilanF (GF5288).
- **التصميم:** مصفوفة سعوية (Capacitive Matrix) بحجم `108x88` بكسل مدمجة داخل زر التشغيل (Power Button).
- **سبب عدم دعمه افتراضياً في لينكس:** الجهاز يستخدم بروتوكول Goodix Milan عبر منفذ USB CDC Data (Interface 1) مع تشفير تدفقي (LFSR Stream Cipher) وضجيج عمودي عالي (Column Fixed Pattern Noise) يحتاج معايرة ثنائية الأبعاد (2D Baseline Equalization) لكشف البصمة بدقة. قمنا بتطوير تعريف كامل مخصص له مدمج في مكتبة `libfprint`.

---

### 2. الملفات الأساسية التي يجب الاحتفاظ بها (Backup)
قبل تغيير نسخة فيدورا أو عمل فورمات، احتفظ بالمجلد التالي أو الملفات الحيوية:
1. **ملف التعريف الرئيسي:**
   `libfprint/libfprint/drivers/goodixmilan.c` (هذا هو الكود المصدري الكامل الذي بنيناه).
2. **أو الأسهل:** نسخ مجلد المشروع بالكامل `goodix-fingerprint-sensor-driver-xgmk5-w` على فلاشة أو رفعه على مستودع GitHub خاص بك.

---

### 3. خطوات التثبيت بعد تنزيل فيدورا جديدة (خطوة بخطوة)

#### الخطوة 1: تحديث النظام وتثبيت حزم التطوير والتبعيات
افتح الطرفية (Terminal) ونفّذ الأمر التالي لتثبيت جميع المتطلبات وأدوات البناء:

```bash
sudo dnf update -y
sudo dnf install -y \
    git \
    gcc \
    gcc-c++ \
    ninja-build \
    python3-pip \
    glib2-devel \
    libusb1-devel \
    libgusb-devel \
    pixman-devel \
    nss-devel \
    libgudev-devel \
    systemd-devel \
    polkit-devel \
    fprintd \
    fprintd-pam \
    authselect
```

قم بتثبيت أداة `meson`:
```bash
sudo dnf install -y meson
# أو إذا لم تكن متوفرة في المستودع:
pip install --user meson
```

---

#### الخطوة 2: تجهيز كود libfprint المخصص

إذا كان مجلد المشروع معك:
```bash
cd ~/Documents/goodix-fingerprint-sensor-driver-xgmk5-w/libfprint
```

> **ملاحظة:** إذا كنت تبدأ من مستودع libfprint الرسمي من الصفر:
> 1. انسخ ملف `goodixmilan.c` إلى مسار `libfprint/libfprint/drivers/goodixmilan.c`.
> 2. أضف السطر `'goodixmilan': {},` داخل `meson.build` في مصفوفة `drivers_info` (سطر 144 تقريباً).
> 3. أضف السطر `'goodixmilan' : files('drivers/goodixmilan.c'),` داخل `libfprint/meson.build` في مصفوفة `driver_sources` (سطر 137 تقريباً).

---

#### الخطوة 3: بناء وتثبيت التعريف (Build & Install)

داخل مجلد `libfprint`، نفّذ الأوامر التالية بالترتيب:

```bash
# 1. تهيئة مسار البناء لمكتبات فيدورا 64-بت
meson setup build --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false

# في حال كان مجلد build موجوداً مسبقاً وأردت إعادة ضبطه:
# meson setup build --wipe --prefix=/usr --libdir=lib64 -Ddrivers=goodixmilan -Ddoc=false -Dintrospection=false

# 2. ترجمة الكود (Compile)
ninja -C build

# 3. تثبيت المكتبة في النظام (ستستبدل libfprint-2.so.2 في /usr/lib64)
sudo ninja -C build install
```

---

#### الخطوة 4: ضبط صلاحيات USB وقواعد udev

لكي يتمكن النظام وخدمة `fprintd` من الوصول للمستشعر وضبط إيقاظ الجهاز:

1. أنشئ ملف القواعد الأول لصلاحيات المستخدم:
```bash
sudo bash -c 'cat << "EOF" > /etc/udev/rules.d/99-goodix.rules
SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", MODE="0666"
EOF'
```

2. أنشئ ملف القواعد الثاني لتفعيل ميزة الإيقاظ (Wakeup):
```bash
sudo bash -c 'cat << "EOF" > /etc/udev/rules.d/99-goodix-wakeup.rules
SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", ATTR{power/wakeup}="enabled"
EOF'
```

3. إعادة تحميل قواعد udev لتطبيقها فوراً:
```bash
sudo udevadm control --reload
sudo udevadm trigger
```

---

#### الخطوة 5: تفعيل تسجيل الدخول بالبصمة في فيدورا (PAM / Authselect)

فيدورا تعتمد على أداة `authselect` لإدارة المصادقة:

```bash
# تفعيل ميزة البصمة في نظام الدخول
sudo authselect enable-feature with-fingerprint

# تطبيق التغييرات
sudo authselect apply-changes

# تشغيل وإعادة بدء خدمة fprintd
sudo systemctl enable --now fprintd
sudo systemctl restart fprintd
```

---

### 4. تسجيل واستخدام البصمة (Enroll & Verify)

#### 1. مسح أي بصمات قديمة تالفة:
```bash
fprintd-delete $USER
```

#### 2. تسجيل بصمة جديدة (Enrollment):
```bash
fprintd-enroll
```
💡 **نصائح هامة أثناء التسجيل:**
- النظام يطلب منك لمس المستشعر حوالي 5 مرات.
- **ضع إصبعك بثبات** ثم ارفعه عندما يطلب منك (التعريف مبرمج لينتظر رفع إصبعك تماماً قبل بدء المحاولة التالية).
- في كل محاولة، حرّك إصبعك زاوية خفيفة (يمين/يسار/أعلى) حتى تغطي البصمة من عدة جهات لضمان فتح سريع من أي زاوية.

#### 3. التحقق من البصمة (Verification):
```bash
fprintd-verify
```
ضع إصبعك وسيظهر لك مباشرة:
```text
Verify result: verify-match (done)
```

---

### 5. ملاحظات هامة حول طبيعة الجهاز وزر التشغيل (Power Button)

1. **الفتح عند إطفاء الشاشة (Blanked / Lock Screen):**
   - المستشعر مدمج فعلياً في زر الباور.
   - عندما تكون الشاشة مطفأة بالكامل (Black Screen)، يدخل سطح المكتب جنوم (GNOME) في وضع حفظ الطاقة ويوقف مؤقتاً استقبال مدخلات PAM للبصمة.
   - **طريقة الفتح بلمسة واحدة:** اضغط على زر الباور (ضغطة فيزيائية) بنفس إصبعك المسجل:
     - الضغطة تقوم بإيقاظ الشاشة فوراً عبر ACPI.
     - في نفس جزء من الثانية، يقرأ المستشعر بصمتك ويقوم بالدخول لسطح المكتب دون الحاجة لإدخال الباسورد.

2. **الاستخدامات المفعلة تلقائياً للبصمة:**
   - شاشة القفل (Lock Screen).
   - تسجيل الدخول عند بدء التشغيل (GDM Login).
   - استخدام `sudo` في الطرفية (تطلب البصمة بدلاً من كلمة المرور).
   - نوافذ الصلاحيات الإدارية (Polkit) لتثبيت البرامج أو تعديل الإعدادات.

---

### 6. استكشاف الأخطاء وإصلاحها (Troubleshooting)

- **لمتابعة لوج المستشعر والخدمة لحظياً:**
  ```bash
  journalctl -u fprintd -f
  ```
- **إذا شعرت أن الخدمة متوقفة أو لا تستجيب:**
  ```bash
  sudo systemctl restart fprintd
  ```
- **للتأكد من أن النظام يتعرف على القطعة:**
  ```bash
  lsusb -d 27c6:5301
  ```
  يجب أن يظهر:
  `Bus ... Device ...: ID 27c6:5301 Shenzhen Goodix Technology Co., Ltd. Fingerprint Reader`
- **إذا حدث خطأ بعد تحديث نظام فيدورا (System Update):**
  في بعض الأحيان، عند تحديث حزمة `libfprint` الرسمية عبر `dnf update`، قد تقوم فيدورا بكتابة النسخة الأصلية فوق المكتبة المعدلة.
  الحل بسيط جداً: فقط ادخل مجلد البناء ونفّذ أمر التثبيت مجدداً:
  ```bash
  cd ~/Documents/goodix-fingerprint-sensor-driver-xgmk5-w/libfprint/build
  sudo ninja install && sudo systemctl restart fprintd
  ```
