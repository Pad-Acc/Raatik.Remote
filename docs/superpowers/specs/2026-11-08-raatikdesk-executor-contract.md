# RaatikDesk: دستور قطعی تحویل به ایجنت

این راهنما مکمل [پلن اصلی](../plans/2026-11-08-raatikdesk-delivery.md) است؛ اجرای feature/release را خودبه‌خود مجاز نمی‌کند. هدف: agent برای محصول/معماری/قرارداد/طراحی/آزمون انتخاب تازه نداشته باشد. syntax و جزئیات بدنهٔ مطابق قرارداد، کار برنامه‌نویسی‌اند؛ مغایرت واقعی repo باید گزارش شود، نه با حدس پوشانده شود.

## EX-C01 — ترتیب خواندن و اجرای ثابت

خواندن: AGENTS/RTK → delivery → core design → سه قرارداد UI/history/update → examples/README → task جاری. همهٔ اسناد در همان checkout R نگه داشته شوند؛ برای W/A نیز اسناد R همراه context ایجنت باشند.

ترتیب taskها: UI-1 → UI-2 → UI-3 → UI-4 → HI-1 → HI-2 → HI-3 → UP-1(W) → UP-2(A سپس R) → UP-3(R) → UP-4(R) → IN-1. در این زنجیره تغییر هم‌زمان دو agent روی shell/FFI/installer نداریم. نوع اجرای agent/reviewer انتخاب مالک است؛ تا این لحظه روش اجرای جدیدی تأیید نشده است. این موضوع انتخاب معماری برای implementer نیست.

هر task: read contract → failing assertion → red به علت behavior/type هدف → implementation → focused green → diff review → commit فقط فایل‌های task. SDK/DB error جای red نیست. شاهد native در IN-1 مستقل از widget-green باقی می‌ماند.

جدول مرجع مستقل:
| task | قرارداد | deliverable غیرقابل تغییر | نمونه/تست |
|---|---|---|---|
|UI-1|UI-C01/02/03|shell با policy فعلی، recent مجزا|raatik_app_shell_test + نمونهٔ کامل|
|UI-2|UI-C03/04|تمام settings موجود، بدون Save عمومی|raatik_settings_behavior_test|
|UI-3|UI-C05|viewport measured مشترک canvas/input|geometry fixture و pointer spy|
|UI-4|UI-C04/06|dialogs/chat/file/toolbar با callbacks واقعی|auxiliary_surfaces + keyboard|
|HI-1|HI-C01/02/03|JSON per UUID، lock/replace، get/note conflict|history-fixtures و2process|
|HI-2|HI-C04|Remote/raw-forward lifetime|F02/F03/F05/F20|
|HI-3|HI-C05/06|سهFFI، query/notes/calendar|history/date widgets + notes|
|UP-1|UP-C01|isolated additive catalog|API201/200/409/401/403|
|UP-2|UP-C02|explicit product/sidecar/receipt/manifest|publisher fakeHTTP، PE/version|
|UP-3|UP-C03..07|download/gate/trusted worker/rollback|Rust/packer fault tests|
|UP-4|UP-C03/07/08|explicit consent/UI/portable READY|widget no-autoapply و native|
|IN-1|تمام|evidence version/hash/config preserved|32visual+20functional cases|

## EX-C02 — مسیر و Git

R=`D:\Projects\RAATIK\RaatikRemote\rustdesk`؛ W=`D:\Projects\RAATIK\1_Main\AutoFi.Web.V3\AutoFiWebV3`؛ A=`D:\Projects\RAATIK\1_Main\AutoFi`. repo root W از `git rev-parse --show-toplevel` ثبت شود؛ مسیر پروژه با root گیت یکی فرض نشود.

پیش از اجرا در هر repo `rtk git status --short` و `rtk git rev-parse HEAD`؛ در R `rtk git submodule status`. فایل‌های planning/prototypes همین task intentional‌اند؛ تغییر unrelated دست‌نخورده. هیچ reset/clean/mass add/stash خودکار. implementation پس از مجوز روی branch تازه در checkout موجود: R=`feat/raatikdesk-core-20261108`، W=`feat/raatikdesk-update-catalog-20261108`، A=`feat/raatikdesk-publisher-20261108`. اگر branch از قبل موجود و مربوط به همین اجرای ادامه‌دار است همان ادامه یابد؛ برخورد نام با کار دیگر =>گزارش، نه overwrite. branch/worktree سیاست صریح بعدی مالک بر این پیش‌فرض مقدم است.

اسناد و نمونه‌ها قبل از source change در یک docs-only commit scoped قابل ثبت‌اند؛ push/merge/release از مجوز implementation نتیجه نمی‌شود. زیرماژول hbb_common تغییر نمی‌کند؛ graph موجود همان repo طبق AGENTS query/update می‌شود، graph تازه ساخته نشود.

## EX-C03 — SDK و commandهای بدون انتخاب نسخه

مقادیر قفل‌شده: Rust1.75.0، cargo-expand1.0.95، FRB1.80.1، Flutter tests/bridge3.22.3، release3.24.5. current global `D:\flutter` متعلق به پروژه‌های دیگر است؛ آن را upgrade/downgrade نکنید. FVM در بررسی این نشست روی PATH نبود؛ عبارت‌های کوتاه fvm flutter در outlineها با commandهای زیر جایگزین شوند.

محل اختصاصی SDKها:
`D:\Toolchains\Flutter\3.22.3\bin\flutter.bat` و `D:\Toolchains\Flutter\3.24.5\bin\flutter.bat`. اگر SDK موجود است version check؛ اگر غایب، پس از مجوز اجرای feature از repository رسمی Flutter دقیق tag متناظر در همان directory clone و precache windows شود؛ هیچ SDK روی C اضافه نشود. برای این برنامه JDK/Android SDK لازم نیست. SDK download/provision failure در baseline ثبت، نه ارتقای نسخه.

```powershell
# R/flutter cwd
rtk proxy D:\Toolchains\Flutter\3.22.3\bin\flutter.bat --version
rtk proxy D:\Toolchains\Flutter\3.22.3\bin\flutter.bat pub get
rtk proxy D:\Toolchains\Flutter\3.22.3\bin\flutter.bat test test/raatik_app_shell_test.dart
# R cwd
rtk proxy cargo +1.75.0 test --features flutter --lib raatik::history_tests
rtk proxy cargo +1.75.0 test --features flutter --lib raatik::update_tests
rtk proxy cargo +1.75.0 test --manifest-path libs/portable/Cargo.toml
```

Bridge دقیق (R cwd؛ در PATH همین command process فقط SDK3.22.3 و toolchain Rust1.75 قرار گیرد):
```powershell
rtk proxy flutter_rust_bridge_codegen --rust-input ./src/flutter_ffi.rs --dart-output ./flutter/lib/generated_bridge.dart --c-output ./flutter/macos/Runner/bridge_generated.h
rtk proxy powershell -NoProfile -Command "Copy-Item -LiteralPath './flutter/macos/Runner/bridge_generated.h' -Destination './flutter/ios/Runner/bridge_generated.h'"
```
generator --version=1.80.1 و cargo-expand --version=1.0.95 قبل آن assert شود. generated files طبق ignore موجود commit نشوند. pubspec فعلی extended_text13.0.0 است؛ تغییر آن برای این feature لازم نیست. در build workflow از نسخه‌های همان workflow استفاده، هیچ silent dependency upgrade.

Native Rust نیازمند LLVM15.0.6/vcpkg مطابق `.github/workflows/raatik-check.yml` و همان VCPKG_COMMIT_ID است؛ اگر فراهم نیست، محیط را مطابق workflow provision کنید یا blocker دقیق ثبت کنید؛ passing Python را جای Rust اعلام نکنید. CI dispatch فقط وقتی مجوز execution شامل آن باشد؛ build release جدا.

در IN-1 همهٔ تست‌های جدید Flutter یک بار با3.24.5 نیز اجرا شوند تا اختلاف local/release پوشش داده شود؛ هر task تکرار کل suite لازم ندارد.

## EX-C04 — میزبان تست API و fixtureها

UP-1 فایل جدید W `tests/AutoFiWebV3.Api.Tests/Features/RaatikDeskVersionApiHost.cs` بسازد:
- pattern همان `FormTutorials/FormTutorialApiHost.cs`، بدون تغییر آن فایل یا تعمیم framework.
- `StartAsync(SupportAssistantPostgresFixture fixture)->Task<WebApplication>` و `Client(WebApplication app,params string[] permissions)->HttpClient`.
- از `SupportAssistant/SupportAssistantPostgresFixture.cs` و collection همان نام استفاده؛ Docker نبود fail روشن، نه skip و نه SuppressPendingModelChanges.
- module فقط RaatikDeskVersion + برای regression endpoints موجود Updates/UpdaterVersion با handlerهای مربوط؛ MediatorOnly، همان permission policy/context accessor/validation موجود.
- auth test-only scheme X-Test-Permissions؛ anonymous بدون header، unauthorized با permission نامرتبط، publisher UpdaterVersions.Manage.
- SecurityTests جدید permission metadata/schema routes را با TestServer بررسی کند؛ HTTP+DB cases در Api.Tests و host فوق. هیچ اتصال production.
- پاک‌سازی فقط جدول‌های fixture DB مربوط در transaction؛ production configuration هرگز resolve نشود.

fixtureهای cross-repo مطابق examples/README کپی شوند. تست real concurrent unique insert از دو DbContext مستقل استفاده کند، نه دو request serial روی یک context. Publish idempotency تمام DTO fieldها را بسنجد.

A test csproj net6.0، Microsoft.NET.Test.Sdk17.11.1، xunit2.9.2، xunit.runner.visualstudio2.8.2 (الگوی پروژهٔ موجود Framework.Tests)؛ project reference به uploader؛ InternalsVisibleTo فقط assembly تست. HTTP fake و delay fake؛ .env واقعی load نشود.

## EX-C05 — تایپ‌های مشترک و جزئیات جاافتاده

- `OwnerIdentity { pid:u32, started_at:u64 }` در history.rs؛ round همیشهu32. HistoryError شامل Busy نیز هست. HistoryPage warnings فقط unreadable_records/future_schema؛ root IO =>Err، نه warning+empty.
- `UpdateService` توابع async check/download/cancel/apply در runtime موجود؛ state sync clone. mutation FFI از worker async به همین runtime dispatch و بدون Runtime::new/block_on. همهٔ timeout/limits در UP-C03/C04.
- نام و signature تمام FFIهای history/update روی همهٔ targetها موجود بماند؛ فقط Windows implementation داخلی cfg شود. برای codegen لینوکس متدها حذف نشوند: non-Windows history=>history_unavailable، update=>unsupported_installation. نوع‌های DTO platform-neutral و Win32 handleها پشت module ویندوز باشند. این قاعده برای job فعلی generate-bridge روی Ubuntu ضروری است.
- Dart `UpdateSnapshot` در update_controller.dart دقیقاً fieldهای wire UP-C03، metadata nullable، receivedBytes:int، installToken/errorCode:String?، installationKind enum. Decode unknown state/schema =>invalid_metadata، نه silently idle.
- `RemoteViewportGeometry` و clearViewportSize از UI-C05؛ متد clear در outline اولیه نیامده بود ولی الزامی است.
- `RaatikAppShell` به هر page وضعیت visible را از ValueNotifier مقصد به controller مربوط منتقل می‌کند؛ constructor slotها همان outline، owner controller در DesktopTabPage و dispose همانجا.
- English error fallback map برای history: Invalid history filter / Note must be plain text up to 2000 characters / Session not found / Note changed in another window / History is busy; try again / Could not read or save history / History was created by a newer version / History is unavailable in this mode.
- English update errors به ترتیب جدول UP-C04: Could not reach the update server / Could not verify the server connection / Invalid release information / No newer version available / Download did not complete / File verification failed; download again / Update is in progress / End active connections before installing / Connection state is unknown; installation stopped / No verified installer is ready / Installation permission was denied / Installation failed; previous version restored / Restore failed; contact support / This installation requires a setup package.
- note dialog maxwidth560، minheight طبیعی، textarea min120 و max300 با scroll داخلی، counter2000، Save/Cancel؛ هنگام save pending disableSave و Close، retry error draft حفظ.
- history get/error جدید در HI-C05 بخشی از scope است؛ pagination برای پیدا کردن note conflict استفاده نشود.
- Windows Config path خالی/unresolvable=>HistoryUnavailable/StateUnknown؛ هرگز fallback به cwd یا پوشهٔ service. worker update root کاربر را با SID/token معتبر resolve و با قالب APP_NAME فعلی ProjectDirs تطبیق دهد؛ environment APPDATA پردازش elevated را به‌جای initiator نخواند.

## EX-C06 — acceptance و تحویل قابل بازبینی

شناسه‌های fixture ثابت هستند. evidence مسیر `docs/superpowers/evidence/2026-11-08-raatikdesk/`:
`baseline.md`، `acceptance.json` (کپی نمونه با نتایج)، `acceptance.md`، `release-checklist.md`، `screenshots/` و `logs/`. فایل‌های EXE، secret، customer screenshot یا capability URL داخل Git نیایند.

برای هر pass: task/caseId، tested repo commits، artifactSHA256، actual runtime version، OS/DPI/locale/theme/window size، command یا action و screenshot/log path. sample JSON statusها همگی not-run باقی بمانند. هیچ snapshot HTML یا Python checker شاهد native acceptance نیست.

حد پذیرش UI: تمام controls مجاز قابل دسترسی، هیچ RenderFlex overflow، keyboard/tab order صحیح، error/empty/loading قابل فهم؛ تغییر ظاهر نسبت به HTML فقط تفاوت مشخص native در UI contract، نه سلیقهٔ ایجنت. تصویر remote چهار گوشه و click≤1remote pixel، بدون کاهش خودکار resolution. تاریخچه30s checkpoint/notes restart/crossprocess ثابت؛ install هیچ session فعال را terminate نکند؛ قدیم و جدید AutoFi endpoints جدا.

فرمان کنترل همین اسناد:
```powershell
rtk proxy python docs/superpowers/plans/2026-11-08-raatikdesk-examples/verify_examples.py
```
این command در این نشست اجرا می‌شود؛ commandهای build/runtime بالا دستور آینده‌اند.

ورودی release فقط مالک: production version، source commit/artifact مورد تأیید، publisher credential از secret store، مجوز deploy/publish. با غیبت آنها implementation و mock tests ادامه یابد، مرحلهٔ publication اجرا نشود. خطای native/Docker/SDK واقعی به‌عنوان blocked مورد مشخص ثبت شود؛ انتخاب جایگزین storage/network/security/UI به ایجنت واگذار نشده است.
