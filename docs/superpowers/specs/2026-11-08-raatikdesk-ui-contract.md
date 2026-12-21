# RaatikDesk: قرارداد قطعی رابط و نمونه‌های پذیرش

این سند مکمل الزامی UI-1 تا UI-4 است. تصمیم‌های زیر جای عبارت‌های کلیِ «مطابق نمونه»، «در صورت نیاز» و «از الگوی موجود استفاده شود» را می‌گیرند. مهندسی رابط در این سند تعیین شده است؛ تأیید قبلی مالک فقط دربارهٔ جهت محصول و ظاهر بوده است. اجرای محصول هنوز مجاز نشده است.

## UI-C01 — مرجع و ترتیب اولویت

1. رفتار، ابعاد و قراردادهای این سند.
2. [نمونهٔ کامل](../../../raatik/design/prototypes/2026-11-08-core-ui/core-pages-v2.html) برای ظاهر صفحهٔ خانه، تنظیمات و ریموت.
3. [نمونهٔ تاریخچه](../../../raatik/design/prototypes/2026-11-08-core-ui/history-update-v1.html) برای فهرست/فیلتر/یادداشت.
4. کنترل‌ها و محدودیت‌های واقعی کد برای قابلیت‌هایی که در HTML نشان داده نشده‌اند.

هیچ CSS یا HTML وارد محصول نمی‌شود. فایل‌های HTML تغییر نمی‌کنند. پنل انتخاب حالتِ demo، اطلاعات ساختگی، Save عمومی تنظیمات و محدودیت ۹رقمی شناسه وارد محصول نمی‌شوند.

فایل‌های مشترک موجود و مالک تغییر:
- `flutter/lib/raatik/theme/tokens.dart`: مقادیر موجود حفظ شود؛ توکن رنگ تازه لازم نیست.
- `flutter/lib/raatik/toolbar/remote_toolbar_bar.dart`: UI-3 چیدمان و UI-4 overflow را تغییر می‌دهند؛ مسیر درست همین است، نه `raatik/remote/`.
- `flutter/lib/raatik/dialogs/dialog_style.dart`: UI-4 از همین decoration استفاده کند.
- `flutter/lib/raatik/settings/settings_shell.dart` و `home/home_layout.dart`: بازترکیب، بدون تغییر API ذخیره.
- `flutter/lib/desktop/pages/desktop_tab_page.dart`: تنها مالک state ناوبری اصلی.
- تمام تغییرات layout با `EdgeInsetsDirectional`/`AlignmentDirectional`؛ فقط شناسه، IP، مسیر فایل و نسخه با LTR isolate.

## UI-C02 — ابعاد و رفتار واکنش‌گرا

اندازه‌ها logical pixel هستند و بر اساس عرض client area اصلی، قبل از حذف sidebar، انتخاب می‌شوند.

| مقدار | Compact: عرض<640 | Medium: 640≤عرض<1200 | Wide: عرض≥1200 |
|---|---:|---:|---:|
| ناوبری اصلی | پایین، ارتفاع64 | rail شروع صفحه، عرض64 | sidebar شروع صفحه، عرض232 |
| حاشیهٔ محتوای صفحه |16|24|32|
| فاصلهٔ کارت‌ها |16|24|24|
| خانه: دریافت/اتصال |عمودی|دو ستون با flex1:1|دو ستون با flex1:1|
| فهرست تاریخچه |کارت عمودی|جدول|جدول|
| جستجو و تاریخ |دو سطر، تمام عرض|یک سطر؛ تاریخ180|یک سطر؛ تاریخ180|
| تنظیمات: انتخاب بخش |dropdown ارتفاع44|rail آیکون64|فهرست بخش‌ها200|
| update banner |متن، سپس دکمه تمام عرض|متن و دکمه در یک سطر|همان medium|

اگر عرض مفید هر کارت خانه پس از padding و navigation کمتر از280 شود، دو کارت عمودی می‌شوند؛ این شرط بر breakpoint غالب است. عرض محتوای اصلی سقف1440 و محتوای تنظیمات سقف900؛ وسط‌چین. تراز بالای کارت‌ها؛ ارتفاع طبیعی، بدون اجبار به یکسان‌شدن ارتفاع.

عنوان صفحه24/bold، عنوان کارت18/bold، متن14/normal، توضیح12/normal، line-height1.6؛ نام فونت موجود IRANSansXFaNum. شناسه و زمان از Latin identifier style موجود استفاده کنند. در text scale2.0 متن برچسب‌ها wrap شود؛ tooltip تنها راه فهم دکمه نباشد.

کارت radius16، کنترل radius12، dialog radius20؛ ارتفاع ورودی اتصال52 و سایر targetها حداقل44. toolbar48، کنترل معمول44 و گروه‌های قدیمی36 مطابق توکن موجود. حرکت180ms easeOutCubic؛ در reduce-motion بدون animation. رنگ‌ها از Theme/RaatikTokens موجود؛ هیچ رنگ سفید/مشکی hardcoded برای dark mode.

### نمونهٔ درخت خانه

```text
NativeWindowChrome (existing)
└─ Existing DesktopTab container
   └─ RaatikAppShell
      ├─ Navigation (home / history / settings, policy filtered)
      └─ IndexedStack, children lazily created once
         └─ Home: one vertical scroll
            ├─ UpdatePanel (only when eligible)
            ├─ Heading
            ├─ ServiceStatus
            ├─ ReceiveSupport + ConnectToPeer
            └─ RecentDevices (existing PeerTabPage behavior)
```

ناوبری selected فقط در حافظهٔ پنجره می‌ماند؛ startup روی home، تغییر سایز انتخاب را reset نمی‌کند. همهٔ timerهای صفحهٔ مخفی با `visible=false` متوقف شوند؛ IndexedStack به‌تنهایی timer را متوقف نمی‌کند. Home/History/Settings یک instance از state دارند. صفحهٔ remote مستقل از این shell می‌ماند.

## UI-C03 — سیاست و اتصال به callbackهای واقعی

- `DesktopTabPage.onAddSetting(initialPage:...)` signature حفظ شود؛ به shell destination=settings و بخش درخواست‌شده هدایت کند، tab تکراری ایجاد نکند. `DesktopSettingPage.switch2page` همچنان کار کند.
- incoming-only: دریافت نمایش، اتصال/دستگاه‌های اخیر/تاریخچه حذف؛ outgoing-only: دریافت حذف، اتصال/تاریخچه موجود.
- `isDisableSettings` معنی حذف تمام صفحهٔ About/General را ندارد. allowlist فعلی `DesktopSettingPage.tabKeys` عیناً حفظ شود. درخواست بخش مخفی به اولین بخش مجاز می‌رود؛ callback بخش مخفی اجرا نمی‌شود.
- General و About باقی می‌مانند؛ Safety با incoming support + !disableSettings + !hideSecurity؛ Display برای !incomingOnly؛ Network با !disableSettings + !hideNetwork؛ Plugin با !incomingOnly + featureEnabled؛ Account با `kRaatikApiEnabled && !disableAccount`؛ Printer با Windows + !hideRemotePrinter. مقدار flagها تغییر نمی‌کند.
- service offline فقط actionهایی را که امروز نیازمند service‌اند غیرفعال می‌کند؛ History و navigation قابل استفاده‌اند. دکمهٔ شروع سرویس به `_handleServiceStart` فعلی و retry به poller فعلی وصل است.
- دریافت به `buildReceiveSupportPanel`، کپی به `buildCopyIdPasswordCta` و اتصال به فرم موجود `ConnectionPage` متصل شود. validation و RawAutocomplete حفظ شود؛ whitespace normalization شناسه از helper موجود، بدون regex ۹رقمی جدید.
- کپی شناسه/رمز از همان callback موجود؛ رمز/توکن هرگز در history، screenshot یا log نوشته نشود.
- نام‌های نمایشی خانه: «اتصال و پشتیبانی»، «دریافت پشتیبانی»، «اتصال به مشتری»، «دستگاه‌های اخیر». معادل انگلیسی: Connection & Support / Receive Support / Connect to Customer / Recent Devices.
- دستگاه‌های اخیر از cache فعلی، بدون تبدیل‌شدن به سابقهٔ زمانی؛ کلیک History فقط مقصد navigation را عوض می‌کند.

## UI-C04 — تنظیمات و صفحات جانبی

ترتیب بخش‌ها همان `DesktopSettingPage.tabKeys`: General, Safety, Display, Network, Plugin, Account, Printer, About پس از اعمال فیلتر. عنوان‌ها: «عمومی و ظاهر»، «امنیت و دسترسی»، «نمایش و کیفیت»، «شبکه و سرور»، «افزونه‌ها»، «حساب»، «چاپگر»، «دربارهٔ برنامه». محتوای هر بخش، validation، dialogs و callback ذخیره از builder فعلی همان بخش برداشته شود؛ هیچ گزینه‌ای حذف یا جایگزین نشود. گزینهٔ immediate-save بلافاصله یک بار callback فعلی را صدا می‌زند؛ فرم دارای Apply/Save فقط دکمهٔ فعلی خودش را دارد. تعویض بخش state فعلی فرم را حفظ می‌کند. دکمهٔ Save عمومی وجود ندارد.

پنجرهٔ اجازهٔ اتصال: نام/شناسهٔ درخواست‌کننده، مجوزهای فعلی، رد و پذیرش؛ focus اولیه روی رد؛ Enter فقط focused action، نه implicit پذیرش. Escape = رد درخواست در پنجرهٔ approval، ولی cancel در credential dialog. پنجرهٔ credentials هرگز با Escape پذیرش/اتصال نمی‌دهد. خطاها در همان dialog و قابل انتخاب/کپی، بدون نشان‌دادن رمز.

Chat: پیام‌ها با ترتیب/اسکرول فعلی، composer و send callback فعلی؛ Shift+Enter خط جدید، Enter ارسال فقط وقتی composer focus دارد و متن غیرخالی است؛ IME composition ارسال نکند. File transfer: دو پنل موجود در medium/wide؛ compact از انتخاب «این رایانه/رایانهٔ مقابل» برای همان پنل‌ها استفاده کند؛ عملیات copy/delete/cancel با تأیید و مجوز فعلی حفظ شوند؛ هیچ mutation تازه‌ای اضافه نشود.

Toolbar در wide/medium: انتخاب نمایشگر، تنظیمات تصویر، کنترل، صفحه‌کلید، گفتگو، بیشتر، قطع اتصال. compact: تصویر، گفتگو، بیشتر، قطع اتصال؛ سایر موارد در More با همان ترتیب موجود. ضبط/صدا/انتقال فایل/چاپ و موارد platform-specific که در لیست بالا نیستند در More باقی می‌مانند. disabled action قابل دیدن با علت و callback غیرقابل اجرا؛ قابلیت hide‌شده طبق سیاست امنیتی در overflow هم پنهان است. قطع اتصال همیشه در آخرین سمت logical و جدا با رنگ danger.

## UI-C05 — هندسه و ورودی

Toolbar قابل dock فعلی حفظ می‌شود. فضای48px روی edge انتخاب‌شده بیرون از image viewport رزرو شود؛ top/bottom از height و left/right از width. کنترل collapse به‌اندازهٔ hitbox خودش بیرون image است؛ وقتی toolbar پنهان است فقط inset همان collapse target رزرو شود، نه48px دیگر. حالت fullscreen به‌اندازهٔ viewport واقعی عمل می‌کند. draggable preview نباید اندازهٔ تصویر را حین drag دائم reset کند؛ commit edge پس از drop.

در `_ViewStyleUpdaterState` فقط آخرین Size در post-frame اعمال شود. ترتیب قطعی:
1. `inputModel.updateImageWidgetSize(currentSize)`.
2. `canvasModel.updateViewportSize(currentSize)` (بدون notify مستقل).
3. `await canvasModel.updateViewStyle()`؛ سپس یک refresh از مسیر فعلی.
4. dispose: `canvasModel.clearViewportSize()`. callback دارای mounted check؛ zero/NaN/infinity نادیده گرفته شود.

`RemoteViewportGeometry`: `final double scale; final Offset offset;` constructor const. `fitRemoteViewport(Size viewport, Size remote)` فقط fit محاسبه کند؛ nonfinite/≤0 =>null. در adaptive، scale=min(ratios) حتی اگر>1 باشد؛ original/custom همان قواعد قبلی. تبدیل pointer برای absolute mode: `remoteOrigin + (localPosition-offset)/scale`؛ rounding/clamp نهایی از input model موجود. خارج تصویر click ارسال نشود؛ wheel/relative mode رفتار فعلی خود را حفظ کنند. offset toolbar دوباره به pointer اضافه/کم نشود.

| viewport | remote | scale | offset | نمونهٔ ورودی مورد انتظار |
|---|---|---:|---|---|
|1000×600|1920×1080|0.5208333333|(0,18.75)|local(500,300) → remote(960,540)|
|600×1000|1920×1080|0.3125|(0,331.25)|local(300,500) → remote(960,540)|
|1280×720|1280×720|1|(0,0)|local(640,360) → remote(640,360)|
|1000×600|1920×1080, origin(-1920,0)|0.5208333333|(0,18.75)|local(500,300) → remote(-960,540)|

DPR در فرمول فوق ضرب دوباره نمی‌شود؛ remote dimensions و local logical viewport از قرارداد فعلی canvas گرفته شوند. تست با DPR1/1.25/1.5/2 باید یک موقعیت remote تولید کند. هیچ callback تغییر resolution/codec در resize صدا زده نشود.

## UI-C06 — مثال تست و ملاک پایان

```dart
// Pump the shell with synthetic pages; this is a test fixture, not product code.
final destination = ValueNotifier(RaatikDestination.home);
await tester.pumpWidget(testApp(
  RaatikAppShell(
    home: const Text('HOME'),
    history: const Text('HISTORY'),
    settings: const Text('SETTINGS'),
    destination: destination,
  ),
  size: const Size(640, 720), locale: const Locale('fa'),
));
destination.value = RaatikDestination.history;
await tester.pump();
expect(find.text('HISTORY'), findsOneWidget);
expect(tester.takeException(), isNull);
```

`testApp` را در `flutter/test/raatik_test_app.dart` به‌صورت test-only بسازید: MaterialApp با theme فعلی، locale، Directionality و MediaQuery پارامترشده؛ fake FFI فقط در test adapter. از snapshot با نام مشتری واقعی استفاده نشود.

تست‌های فعلی دقیق: `raatik_home_layout_test.dart`، `raatik_responsive_matrix_test.dart`، `raatik_rtl_home_test.dart`، `raatik_identifier_widgets_test.dart`، `raatik_service_gate_test.dart`، `raatik_svc_status_poller_test.dart`، `raatik_theme_test.dart`، `raatik_tokens_test.dart`، `raatik_bidi_test.dart`. فقط assertionهای ساختار قدیمی Row/Column با نتیجهٔ دیداری/عملکردی جایگزین شوند؛ assertionهای permission/state حذف نشوند.

UI-1 تا UI-4 با تست widget تمام می‌شوند؛ ادعای رفع #800 و پذیرش ظاهر فقط پس از سناریوهای native در IN-1. ماتریس اجرایی و نمونهٔ خروجی در [examples](../plans/2026-11-08-raatikdesk-examples/README.md).
