# بررسی سازوکار به‌روزرسانی اتوفای برای راتیک‌دسک

تاریخ بررسی کد: 2026-11-08. درخواست مالک: «مثل بروز رسانی های اتوفای عمل کند؛ دقیق بررسی کن». این گزارش بررسی سورس فعلی است؛ سلامت سرویس‌های production یا انتشار نسخه را تأیید نمی‌کند.

## نتیجه و تصمیم پیشنهادی

همان زنجیرهٔ انتشار اتوفای استفاده شود: ابزار انتشار فعلی، RaatikDrive، ثبت نسخه در API راتیک، بررسی نسخه از داخل برنامه و دریافت فایل. برای راتیک‌دسک فهرست نسخه و endpoint مستقل اضافه شود. نصب با سازوکار Windows خود راتیک‌دسک انجام شود؛ ZIP و نصب‌کنندهٔ حسابداری برای این EXE مناسب نیستند. کلید امضای جدید و میزبان انتشار جداگانه در این نسخه لازم نیست.

## شواهد مستقیم

ریشهٔ A: `D:/Projects/RAATIK/1_Main/AutoFi/`

ریشهٔ W: `D:/Projects/RAATIK/1_Main/AutoFi.Web.V3/AutoFiWebV3/`

ریشهٔ D: `D:/Projects/RAATIK/FileServer/RaatikDrive/`

| بخش | مسیر و محل | رفتار فعلی و اثر بر پلن |
|---|---|---|
| ساخت بسته | A `tools/setup/Package-Update.ps1:18–74` | کنترل hash خروجی ساخت، فایل‌های متعلق به برنامه، ZIP جداگانهٔ Update و Updater، قرار دادن updater کلاینت در UpdaterNext. همین کنترل سازگاری نسخه/خروجی برای EXE راتیک‌دسک لازم است؛ ساختار ZIP کپی نشود. |
| ارسال فایل | A `AutoFi.Acc.UpdateUploader/Program.cs:30–169` | بیش از 5 MiB از مسیر chunked؛ قطعات 32 MiB؛ StartChunkedUpload، UploadChunk، CompleteChunkedUpload؛ vault و دریافت checksum. مسیر مشترک قابل استفاده است. |
| اعتبار بسته | همان فایل `380–448` | فقط Update-X.Y.Z.zip یا Updater-X.Y.Z.zip و باینری‌های AutoFi با نسخه و commit مشترک می‌پذیرد؛ EXE راتیک‌دسک امروز پشتیبانی نمی‌شود. شاخهٔ صریح محصول لازم است. |
| ثبت نسخه | همان فایل `505–558` | ورود با حساب انتشار؛ POST با Bearer به autofi-versions یا updater-versions؛ فعلاً version/releaseDate/downloadUrl؛ checksum دانلود در این DTO منتقل نمی‌شود. راتیک‌دسک size/hash را نیز ثبت کند. |
| میزبان‌ها | همان فایل `580–609` | پیش‌فرض‌های `https://drive.raatik.com` و `https://api.raatik.com`؛ اسرار از محیط انتشار. هیچ مقدار secret برای این بررسی خوانده نشده است. |
| کاتالوگ عمومی | W `src/AutoFiWebV3.Api/Features/Updates/UpdatesModule.cs:17–135` | last-version و get-version-link با وجود AllowAnonymous در handler مجوز X-Public-Key/X-License-Key را کنترل می‌کنند؛ 401/403. endpointهای updater بدون مجوز حسابداری‌اند. ثبت نسخهٔ راتیک‌دسک در این دو کاتالوگ اشتباه است. |
| آخرین نسخه/لینک | W `Features/Updates/Queries/GetLatestVersionQuery.cs:14–35` و `GetVersionLinkQuery.cs:14–21`، زیر `src/AutoFiWebV3.Api/` | آخرین نسخه با تاریخ انتشار/ساخت انتخاب می‌شود؛ URL همان مقدار ذخیره‌شده است. راتیک‌دسک مرتب‌سازی عددی نسخه می‌خواهد تا ثبت مجدد نسخهٔ قدیمی باعث عقب‌گرد نشود. |
| مجوز انتشار | W `src/AutoFiWebV3.Api/Features/UpdaterVersion/UpdaterVersionModule.cs:19–43` | نوشتن کاتالوگ نیازمند UpdaterVersions.Manage است؛ همین گروه مسئول انتشار می‌تواند endpoint اختصاصی راتیک‌دسک را مدیریت کند. |
| لینک پایدار | D `src/Raatik.RaatikDrive/Controllers/ApiController.cs:170–200` و `Services/FileStorage/StorageService.cs:341–358` | Complete لینک دائمی vault با download token می‌دهد؛ URL باید کامل نگهداری شود ولی query در log چاپ نشود. |
| دانلود واقعی | D `src/Raatik.RaatikDrive/Controllers/FilesController.cs:96–136` و `ApiController.cs:224–256` | دانلود به URL موقت object storage هدایت می‌شود. ممنوعیت مطلق تغییر host دانلود را خراب می‌کند؛ HTTPS، محدودیت redirect و hash انتهایی لازم‌اند. |
| نصب اتوفای | A `AutoFi.Acc.Updater/FrmMain.cs:33–35, 871–910, 1154–1220, 1293–1410` | بررسی API، هدر مجوز، دانلود tmp و Range، پشتیبان و اعمال ZIP/restore. نصب به پوشه‌های Server/Client وابسته است. |
| مسیر شبکهٔ داخلی | A `AutoFi.Acc.Forms/Login/FrmLogin.cs:580–655` و `AutoFi.Acc.Forms.Server/Controllers/UpdateController.cs:23–41` | کلاینت نسخهٔ سرور حسابداری را مقایسه و ZIP را از همان سرور دریافت می‌کند؛ این وابستگی به سرور حسابداری برای راتیک‌دسک ایجاد نشود. |
| محدودیت امنیتی موجود | A `AutoFi.Acc.Updater/FrmMain.cs:25–29,746–805` و uploader `SubmitVersionInfo` | updater اعتبار گواهی را نادیده می‌گیرد و کنترل ZIP جای hash معتبر از API نیست. این رفتارها برای مسیر جدید تکرار نشوند؛ اصلاح عمومی updater اتوفای خارج از این کار است. |

## دامنهٔ تغییر لازم

1. AutoFi.Web.V3: جدول/endpoint اختصاصی RaatikDeskVersion و migration افزایشی، بدون تغییر endpoint و دادهٔ اتوفای.
2. AutoFi UpdateUploader: گزینهٔ `--product raatikdesk`، اعتبارسنجی EXE و ثبت size/hash؛ حفظ مسیر پیش‌فرض اتوفای.
3. RaatikDesk: بررسی API، اعلان و دانلود با رضایت، نصب امن در حالت بدون اتصال، حفظ تنظیمات و تاریخچه.
4. RaatikDrive: استفاده از API فعلی و ایجاد site انتشار `raatikdesk-updates` هنگام استقرار؛ نیاز به تغییر سورس مشاهده نشد.

به‌دلیل early-return فعلی custom client، نصب دستی نخستین نسخهٔ دارای آپدیت لازم است. نسخه‌های بعدی می‌توانند این مسیر را استفاده کنند.

## نکتهٔ بستهٔ Windows راتیک‌دسک

در مخزن `rustdesk`، `build.py:445–473` runner را با `libs/portable` بسته‌بندی و به `RaatikDesk-<version>-install.exe` تبدیل می‌کند. `libs/portable/src/main.rs:189` و `src/core_main.rs:122–128` نام install.exe را به ورود خودکار به نصب تعبیر می‌کنند؛ اجرای نسخهٔ پرتابل جدید باید صریحاً `--noinstall` داشته باشد. شمارهٔ نسخهٔ `libs/portable/Cargo.toml` و resource بسته نیز باید با runner کنترل شود. hash فایل دانلودشده hash بسته است، نه hash runner استخراج‌شده. این تفاوت در UP-2/UP-3/UP-4 پوشش داده شده است.

## حدود اطمینان

graphify و فایل‌های سورس خوانده شدند. دانلود از production، مجوز حساب انتشار، وجود site جدید، redirect واقعی، اجرای UAC و نصب روی دستگاه واقعی بررسی نشدند. تست این موارد در UP-1 تا UP-4 و IN-1 قرار دارد. لینک‌های production جدید در این گزارش پیشنهادی‌اند و هنوز ایجاد نشده‌اند.
