# نمونه‌های اجرایی پلن راتیک‌دسک

این بسته همراه پلن به ایجنت تحویل داده شود؛ داده‌ها ساختگی‌اند، بدون EXE قابل اجرا، credential یا لینک دانلود معتبر.

| فایل | مصرف |
|---|---|
|[history-fixtures.json](history-fixtures.json)|HI-1/HI-2/HI-3: record، query، date boundary، duration، note conflict|
|[update-fixtures.json](update-fixtures.json)|UP-1 تا UP-4: metadata، state، comparison، bad inputs، HTTP status|
|[acceptance-cases.json](acceptance-cases.json)|IN-1:32 حالت بصری native و20 سناریوی عملکردی؛ همگی not-run|
|[code-examples.md](code-examples.md)|مثال assertion و مصرف قرارداد|
|[verify_examples.py](verify_examples.py)|کنترل آفلاین نمونه‌ها، نه تست محصول|

از ریشهٔ rustdesk:
```powershell
rtk proxy python docs/superpowers/plans/2026-11-08-raatikdesk-examples/verify_examples.py
```
خروجی: `PASS: 3 fixture files; 32 native visual cases; 20 functional cases; examples only.`

bytes متن abc، hash واقعی آن، version2026.11.9، commit صفر و token fixture-not-valid فقط نمونه‌اند. abc فایل PE نیست و uploader واقعی باید آن را رد کند؛ تست downloader fake launcher دارد، هیچ نمونه‌ای اجرا/منتشر نشود.

## مرجع تصویری

[core-pages-v2.html](../../../../raatik/design/prototypes/2026-11-08-core-ui/core-pages-v2.html) و [history-update-v1.html](../../../../raatik/design/prototypes/2026-11-08-core-ui/history-update-v1.html) با font همراه مستقیم باز می‌شوند. ظاهر با این فایل‌ها و [UI contract](../../specs/2026-11-08-raatikdesk-ui-contract.md) سنجیده شود؛ منطق mock جای قرارداد محصول نیست.

## مصرف در تست و پذیرش

- Rust R: include_str در history_tests/update_tests به همین JSON؛ DTO واقعی decode شود.
- Flutter R: test-only loader با File('../docs/superpowers/plans/2026-11-08-raatikdesk-examples/...')، cwd=flutter؛ fixture هرگز asset اپلیکیشن نیست.
- W: UP-1 update-fixtures.json را عیناً به `tests/AutoFiWebV3.Api.Tests/Features/Fixtures/raatikdesk-update.json` با Content CopyToOutputDirectory=PreserveNewest کپی کند.
- A: UP-2 همان JSON را به `AutoFi.Acc.UpdateUploader.Tests/Fixtures/raatikdesk-update.json` با همان تنظیم کپی کند.
- hash کپی‌ها با منبع R برابر؛ fixtureهای چند repo مستقل تغییر نکنند.
- PE واقعی تست resource از tiny Windows test build تولید شود، نه دانلود/اجرای فایل ناشناس.
- IN-1 یک کپی acceptance-cases.json در evidence ایجاد کند؛ نمونهٔ اصلی دست‌نخورده. status=not-run/pass/fail/blocked؛ evidence=مسیر شاهد. pass نیازمند artifact hash، تاریخ، نسخه/toolchain و شاهد است.
- F18 هر8surface را در480x680/textScale2 آزمایش می‌کند؛ F01 هرDPI100/125/150/200.32 ردیف visual ترکیب‌های اجباری‌اند؛ حذف ردیف برای سبزشدن ممنوع.
