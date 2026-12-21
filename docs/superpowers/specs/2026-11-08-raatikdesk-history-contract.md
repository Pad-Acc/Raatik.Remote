# RaatikDesk: قرارداد قطعی تاریخچه، FFI و خطاها

مکمل الزامی HI-1 تا HI-3؛ مقادیر این سند تصمیم مهندسی این پلن‌اند، نه قابلیت ساخته‌شده. [نمونه‌های JSON و سناریوها](../plans/2026-11-08-raatikdesk-examples/README.md) ورودی تست‌ها هستند.

## HI-C01 — دامنه و مالکیت فایل‌ها

هر Windows user در همان کامپیوتر، داخل profile فعلی RaatikDesk خودش. اکانت پشتیبان تازه، تشخیص هویت سازمانی و اشتراک بین Windows users اضافه نشود. فقط اتصال‌های خروجی authenticated، شامل desktop/file_transfer/port_forward/rdp/camera/terminal. شروع feature به بعد؛ هیچ backfill از RecentDevices.

`Config::path("history/v1")` با همان APP_NAME جاری در پردازش تعاملی resolve شود. در service/LocalSystem history ساخته نشود. مسیر از Flutter دریافت نشود؛ تست تنها constructor داخلی root موقت دارد.

```text
<existing-profile>/history/v1/
  <lowercase-uuid>.json
  <lowercase-uuid>.lock
  .<uuid>.<random-uuid>.tmp   # only during transaction
```

فایل‌های lock ثابت، byte0/length1؛ پاک‌کردن lock هنگام پایان transaction ممنوع چون writerهای منتظر ممکن است روی inode قدیمی باشند. schema1 با UTF-8 بدون BOM و newline انتهایی؛ pretty یا compact بودن storage برای رفتار مهم نیست ولی نمونه‌ها pretty هستند. هیچ lock سراسری برای کل مجموعه نگه داشته نمی‌شود.

فایل‌های قطعی:
- `src/raatik/history.rs`: types, validation, search normalization, interval clock/lifecycle.
- `src/raatik/history_store.rs`: Windows owner probe و transaction.
- `src/raatik/history_tests.rs`: fixture/fault/concurrency/lifecycle tests.
- `src/client/io_loop.rs`: hook Remote، بدون ایجاد record در callback عمومی Session.
- `src/port_forward.rs`: عمر هر raw transport.
- `src/flutter_ffi.rs`: دو function مشخص HI-C05.
- `flutter/lib/raatik/history/history_repository.dart`: DTOها، decode و adapter.
- `history_page.dart`: controller/widget/date formatting؛ `history_note_dialog.dart`: note draft.
- `flutter/pubspec.yaml` و فایل tracked `flutter/pubspec.lock`: فقط اضافه‌کردن shamsi_date1.1.1 و تغییر resolution ضروری آن.
- `src/lang/fa.rs`: کلیدهای جدید این سند؛ انگلیسی از fallback key؛ `en.rs` تنها اگر کلیدی واقعاً English override نیاز دارد. template و سایر زبان‌ها دست‌نخورده.

## HI-C02 — ساختار داده و اعتبارسنجی

`HistoryRecord` شامل تمام fieldهای زیر است؛ فیلد optional حذف نمی‌شود، null می‌گیرد. decode schema را قبل از deserialize مدل کامل بخواند.

| field | Rust | قاعده |
|---|---|---|
|schema|u32|دقیقاً1|
|record_id|String|UUIDv4 lowercase canonical؛ فقط backend می‌سازد|
|connection_type|String|یکی از شش مقدار HI-C01|
|peer_id|String|شناسهٔ واقعی؛ غیرخالی؛ حداکثر1024 Unicode scalar|
|peer_name|String|نام/alias هنگام شروع؛ حداکثر512 scalar؛ بدون نام =>peer_id|
|started_at_utc_ms|i64|UTC epoch ms هنگام احراز هویت|
|ended_at_utc_ms|Option<i64>|زمان مشاهده‌شدهٔ پایان؛ active/interrupted=null|
|elapsed_ms|u64|monotonic duration؛ هرگز با ساعت دیواری محاسبه نشود|
|checkpoint_at_utc_ms|i64|آخرین زمان دیواری checkpoint موفق|
|status|String|active / completed / interrupted|
|owner_pid|u32|process صاحب transport|
|owner_started_at|u64|Windows FILETIME creation ticks؛ صرف PID کافی نیست|
|note|String|plain text؛ حداکثر2000scalar|
|note_revision|u64|شروع0؛ هر تغییر واقعی note یک افزایش|

ساعت سیستم ممکن است عقب برود؛ `ended_at_utc_ms < started_at_utc_ms` به‌تنهایی record را خراب نمی‌کند. duration همچنان معتبر است؛ UI زیر زمان‌ها توضیح «ساعت سیستم تغییر کرده است.» می‌دهد. نام peer در اولین شروع snapshot می‌شود؛ تغییر alias آینده تاریخچهٔ قدیم را تغییر نمی‌دهد. مقدار نام طولانی به512scalar کوتاه شود؛ شناسهٔ غیرمعتبر/بیش‌ازحد فقط ثبت تاریخچه را با warning متوقف می‌کند، نه اتصال.

Note: CRLF/CR به LF normalize، trim خودکار نشود، متن فقط whitespace به empty تبدیل شود؛ ذخیرهٔ متن مساوی با note فعلی revision را افزایش نمی‌دهد. شمارش با Rust chars/Dart runes؛ نه UTF-16 code units. حروف کنترلی جز LF و TAB رد شوند؛ HTML escape فقط وظیفهٔ renderer است و متن در storage دستکاری markup نمی‌شود. rich text/link execution وجود ندارد.

record JSON >32768byte یا UTF-8 نامعتبر => unreadable، بدون overwrite. future schema>1 => future_schema و فقط read-only omission. UUID filename با record_id متفاوت => unreadable. فایل temp/lock در query حساب نمی‌شود.

## HI-C03 — transaction و recovery

`HistoryError` دقیق: `Io, Busy, InvalidInput, NotFound, NoteConflict, FutureSchema`. پیام FFI از HI-C05، نه مسیر خام filesystem.

الگوریتم مشترک insert/checkpoint/finish/save_note/recover:
1. UUID validate؛ lock file را با CreateFileW و sharing READ|WRITE (بدون DELETE) باز کن.
2. LockFileEx EXCLUSIVE|FAIL_IMMEDIATELY، offset0 length1. busy: در blocking worker تا2ثانیه با فاصله25ms تلاش؛ سپس Busy. هیچ lock در async await نگه ندار.
3. record تازه را از disk بخوان؛ future schema هرگز overwrite نشود؛ insert روی existing همان UUID خطای InvalidInput بدهد.
4. تغییر فقط fieldهای operation؛ checkpoint/finish note+revision فعلی را نگه دارند. elapsed=max(previous, measured)؛ checkpoint روی completed/interrupted no-op.
5. temp در همان directory، create_new، write_all، sync_all.
6. existing destination: ReplaceFileW؛ نخستین insert: MoveFileExW با WRITE_THROUGH و بدون REPLACE_EXISTING. شکست => فایل قبلی باقی بماند، success گزارش نشود. temp خود operation best-effort حذف شود.
7. unlock و close در RAII. عملیات خواندن با FILE_SHARE_READ|WRITE|DELETE و همان lock protocol انجام شود تا replace با reader رقابت نکند.
8. old leftover temp از crash فقط نادیده گرفته شود؛ cleanup/retention خودکار در V1 نداریم.

owner probe: OpenProcess با QUERY_LIMITED_INFORMATION/SYNCHRONIZE، GetProcessTimes؛ PID absent یا creation-time متفاوت =>Dead؛ process موجود با creation-time یکسان =>Alive؛ access denied/ابهام=>Unknown. فقط Dead با lock و بررسی مجدد status active، به interrupted تبدیل شود. ended=null و elapsed همان آخرین checkpoint؛ heartbeat قدیمی دلیل death نیست. recovery در نخستین query و سپس هر refresh انجام شود؛ کار blocking خارج UI.

حد تضمین: sync/replace از overwrite ناقص و رقابت عادی محافظت می‌کند؛ خرابی سخت‌افزار/از دست رفتن volume تضمین‌شده نیست. connection active که crash می‌کند حداکثر زمان پس از آخرین checkpoint ثبت‌نشده می‌ماند؛ «حداقل …» نشان داده شود.

### مثال رقابت

```text
disk: elapsed=30000, note="", revision=0
A reads revision0; user types "پیگیری فردا"
B checkpoint acquires lock → elapsed60000, note"", revision0
A acquires lock → rereads elapsed60000; save note; revision1
result: elapsed60000, note"پیگیری فردا", revision1
C save expectedRevision0 → note_conflict; disk unchanged
```

## HI-C04 — lifecycle دقیق و انواع transport

نقطهٔ ثبت قطعی در `src/client/io_loop.rs`، شاخهٔ `Remote::handle_msg_from_peer → LoginResponse::PeerInfo` است؛ قبل از `handler.handle_peer_info(pi)`. callback عمومی `Session::handle_peer_info` در `ui_session_interface.rs` record نسازد چون port/RDP هم آن را صدا می‌زنند و round را حمل نمی‌کند.

- به Remote فیلد `history_interval: Option<(u32, HistoryInterval)>` و `history_round:u32` اضافه شود؛ در ورود `io_loop(...,round:u32)` مقدار round ذخیره شود. هیچ history state در Session clone اضافه نشود.
- اولویت kind همان تعیین conn_type فعلی io_loop؛ camera/file_transfer/terminal/default. نام snapshot از peer info و alias فعلی انتخاب شود: alias غیرخالی، سپس hostname، سپس peer_id. رمز خوانده نشود.
- اولین PeerInfo هر round: HistoryInterval::start؛ duplicate همان round no-op؛ round قدیمی callback جدید را نمی‌بندد.
- interval دادهٔ immutable آغاز را نگه دارد، Instant، UUID و Arc store؛ finish flag اتمیک برای idempotency. `record_id(&self)->&str`، `checkpoint(&self)->Result<(),HistoryError>`، `finish(&self)->Result<(),HistoryError>`.
- هر30ثانیه از مسیر timer io_loop، checkpoint به worker blocking ارسال شود؛ یک checkpoint pending بیشتر نشود. finish پشت pending checkpoint اجرا شود تا پایان عقب نرود.
- `handle_disconnected(round)` فقط interval با همان round را finish کند. اگر callback برای round قدیمی است record مربوط به همان interval می‌تواند finalize شود، ولی state interval جدید دست‌نخورده می‌ماند. خروج عادی/error/insecure-decline همگی finalizer مشترک دارند.
- Drop normal برنامه enqueue finalization می‌کند؛ process kill/crash به recovery تکیه دارد، نه ادعای اجرای Drop.

Port/RDP:
- در `connect_and_login` پس از PeerInfo، شروع interval با kind=rdp یا port_forward؛ generic handler هیچ record اضافه نمی‌کند.
- signature خروجی از `ResultType<Option<Stream>>` به `ResultType<Option<AuthenticatedForward>>`؛ struct خصوصی در port_forward: `stream:Stream, history:Option<HistoryInterval>`.
- closure spawned در listener این struct را به `run_forward(forward, authenticated)` می‌دهد. end/error/drop =>finish؛ هر accepted raw connection جدا، listening socket هیچ record ندارد.
- UP-3 بعداً `admission:ConnectionLease` به همین struct اضافه می‌کند؛ این تنها تغییر قرارداد بین دو تسک است.

خطای insert: UUID/start/Instant در حافظه می‌مانند؛ در checkpoint بعدی همان record با زمان شروع اولیه insert شود، نه session تازه. finish اگر هنوز insert نشده یک بار آخر تلاش کند. در هر failure، در پنجرهٔ همان اتصال warning غیرمسدودکننده «ثبت تاریخچه روی این رایانه انجام نشد؛ اتصال برقرار است.» با action «تلاش دوباره» نمایش داده شود؛ warning در UI transport از مسیر موجود error/status UI، بدون msgbox مسدودکننده. HistoryPage خطای query/records را جدا نشان می‌دهد؛ تضمینی برای انتقال warning پردازش ازبین‌رفته وجود ندارد و record خیالی ساخته نمی‌شود.

## HI-C05 — FFI و مدل Flutter

`raatik_history_query(query_json:String)->Result<String,String>`؛ `raatik_history_save_note(record_id:String,expected_revision:u64,note:String)->Result<String,String>`. Windows interactive فقط؛ غیرWindows یا service =>`history_unavailable`. generated bridge worker async؛ در Rust sync FFI خود worker کار disk را انجام دهد، nested runtime نسازید.

Query JSON، تمام keyها:
```json
{"search":"۱۲۳","from_utc_ms":null,"to_utc_ms":null,"offset":0,"limit":20}
```
limit1..100 و offset0..u32max؛ search≤256scalar؛ from>=to =>invalid_query. unknown query keys رد شوند. خروجی:
```json
{"records":[],"total":0,"warnings":[]}
```

save success: تمام HistoryRecord؛ failure `Err` فقط یکی از codeها:
| code | متن فارسی | رفتار |
|---|---|---|
|invalid_query|فیلتر تاریخچه معتبر نیست.|query اصلاح/refresh؛ داده قبلی حذف نشود|
|invalid_note|یادداشت باید حداکثر ۲۰۰۰ نویسه و متن ساده باشد.|dialog باز؛ focus متن|
|not_found|این جلسه در تاریخچه پیدا نشد.|dialog باز؛ refresh list|
|note_conflict|یادداشت در پنجرهٔ دیگری تغییر کرده است.|draft حفظ؛ latest نمایش؛ ذخیره خودکار ممنوع|
|history_busy|تاریخچه در حال ذخیره است؛ دوباره تلاش کنید.|retry همان action|
|history_io|خواندن یا ذخیرهٔ تاریخچه انجام نشد.|داده قبلی/متن draft حفظ|
|future_schema|این تاریخچه با نسخهٔ جدیدتری ساخته شده است.|read-only warning؛ هیچ reset|
|history_unavailable|تاریخچه در این حالت در دسترس نیست.|action غیرفعال|

warnings query: فقط `unreadable_records`/`future_schema`؛ اگر root غیرقابل خواندن است Err(history_io)، نه فهرست خالی. متن unreadable: «بعضی از سابقه‌ها قابل خواندن نیستند؛ فایل‌ها حفظ شده‌اند.» نمایشهش یکبار بالای فهرست.

Dart DTOها در history_repository:
- `HistoryQuery` و `HistoryRecord` مطابق field/typeها، epoch به int؛ UTC به DateTime فقط در formatter.
- `HistoryPage` داده؛ برای تداخل اسم، widget از این پس `RaatikHistoryPage`.
- `HistoryRepository`: همان دو Future در پلن؛ `FfiHistoryRepository` implementation.
- `HistoryUiController extends ChangeNotifier`: `Future<void> refresh()`، `setSearch(String)`، `setFilter(HistoryDateFilter)`، `Future<void> goToPage(int zeroBased)`، `setVisible(bool)`، `dispose()`. نام کلاس در history_page.dart.
- search debounce300ms؛ generation counter مانع اعمال response قدیمی. filter/search =>page0. pagination دکمهٔ قبل/بعد با20row، نه infinite append؛ refresh همان صفحه را replace می‌کند، manual refresh بهpage0 می‌رود. اگر total کم شد page به آخرین صفحهٔ موجود clamp شود.
- هنگام visible و وجود active record، هر30ثانیه query همان page؛ هنگام note dialog polling می‌تواند ادامه یابد ولی draft دست‌نخورده می‌ماند. dispose/hidden timer را قطع کند.
- note conflict با lookup دقیق حل شود: `raatik_history_get(record_id:String)->Result<String,String>` / `Future<HistoryRecord> get(String recordId)`. فایل دقیق تحت lock خوانده شود، بدون search/scan/pagination. HI-1 `HistoryStore::get(&self,id:&str)->Result<HistoryRecord,HistoryError>` را تولید کند.
- conflict dialog latest read-only و draft editable؛ دکمه «بارگذاری یادداشت ذخیره‌شده» draft را replace می‌کند؛ «ذخیرهٔ متن من» فقط پس از کلیک کاربر با revision تازه انجام شود. پس از conflict هیچ auto retry با revision جدید.

## HI-C06 — جستجو، تاریخ و مثال

Search: trim بیرونی query، تبدیل ارقام فارسی/عربی بهASCII، ي/ى→ی، ك→ک، Unicode lower-case. substring نرمال‌شده بر peer_id یا peer_name؛ note جستجو نمی‌شود. فاصله‌های داخلی اسم حذف نمی‌شوند؛ برای numeric ID رشتهٔ فقط رقم/فاصله، فاصله حذف شود تا «۱۲۳ ۴۵۶» با123456 برابر شود. sort started desc سپس record_id lexicographic ascending.

فیلتر: all(null,null)، today(local00:00,tomorrow00:00)، yesterday(yesterday00:00,today00:00)، lastSevenDays(today-6calendarDays00:00,tomorrow00:00)؛ هر boundary مستقل local→UTC. criterion started_at، نه ended_at. clock injection در تست؛ time zone پیش‌فرض OS است، نه ثابت تهران در محصول.

مثال timezone Asia/Tehran برای today=2026-11-08:
- from=2026-11-07T20:30:00Z؛ to=2026-11-08T20:30:00Z.
- Persian date=۱۴۰۵/۰۸/۱۷؛ English=2026/11/08.
- session09:30 تا09:47:30 local =>duration17:30، فارغ از timezone.
- duration floor(ms/1000)، قالب HH:MM:SS و hour بدون سقف24؛ active prefix «در حال اتصال —»، interrupted «حداقل» و end «نامشخص». زمان‌های روز HH:mm:ss، تاریخ yyyy/MM/dd.
- completed0ms=>00:00:00؛ interrupted30000ms=>«حداقل 00:00:30».
- نوع غیرdesktop با برچسب ثانویه: «انتقال فایل»، «تونل»، «RDP»، «دوربین»، «ترمینال». نوع desktop برچسب اضافه ندارد.

## HI-C07 — تست‌ها و خروجی نمونه

نام‌های کامل Rust test modules: `raatik::history_tests`؛ helper child `raatik::history_tests::writer_process_helper` با env فقط `RAATIK_HISTORY_TEST_ROOT` و `RAATIK_HISTORY_TEST_MODE`. parent temp path می‌سازد و فقط همان directory را cleanup می‌کند. helper بدون env فوراً return، داده واقعی را لمس نمی‌کند.

همهٔ نمونه‌های `history-fixtures.json` به DTO decode شوند؛ caseهای lifecycle و Unicode به assertهای پلن تبدیل شوند. Fixture start epoch از ISO کنترل می‌شود؛ owner PIDها ساختگی و process probe fake است. برای concurrency آزمون واقعی process جدا و real temporary filesystem لازم است. fault seam فقط test: failure در create_temp/write/flush/replace؛ bytes قبلی و note حفظ شوند.

نمونهٔ شبه‌تست قرارداد (اسامی fixture در فایل نمونه‌اند):
```rust
let page = store.query(&fixtures.today_query)?;
assert_eq!(page.total, 2);
assert_eq!(page.records[0].connection_type, "file_transfer");
let updated = store.save_note(&fixtures.completed_id, 0, "پیگیری فردا")?;
assert_eq!(updated.note_revision, 1);
assert!(matches!(store.save_note(&fixtures.completed_id, 0, "قدیمی"),
                 Err(HistoryError::NoteConflict)));
```

هیچ تست موفق در این مرحله ادعا نشده است؛ فایل verify_examples فقط سازگاری دادهٔ نمونه را کنترل می‌کند.
