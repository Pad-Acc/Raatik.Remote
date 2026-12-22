# RaatikDesk: قرارداد قطعی انتشار، دانلود و نصب

مرجع الزامی UP-1 تا UP-4؛ این سند جای توصیف کلی update lease و privileged handoff در پلن اولیه را می‌گیرد. انتخاب‌های زیر تصمیم مهندسی پلن‌اند، نه قابلیت ساخته‌شده. [شواهد اتوفای](2026-11-08-autofi-update-reference.md)، [نمونه‌ها](../plans/2026-11-08-raatikdesk-examples/README.md).

## UP-C01 — API و persistence

API همان WebV3 و Drive همان سرویس موجود:
- public GET `/api/Updates/raatikdesk/latest` و `/api/Updates/raatikdesk/versions/{version}`.
- POST `/api/raatikdesk-versions` با `Permissions.Versions.Manage`.
- V1 فقط stable/windows-x86_64؛ پارامتر product/channel/platform در GET نداریم.
- GET نیازمند login/accounting license نیست؛ publisher از login فعلی/Bearer استفاده می‌کند.

DTO دقیق `RaatikDeskVersionDto(int Schema,string AppId,string Platform,string Version,DateTimeOffset ReleaseDate,string DownloadUrl,long SizeBytes,string Sha256)`؛ JSON camelCase و تمام fieldها required. schema=1، appId=RaatikDesk، platform=windows-x86_64؛ version regex `^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$` با componentهای int32. چهار جزء/prerelease/buildmetadata/leadingzero در API رد؛ current version قدیمی با صفر پیشرو فقط برای comparison عددی normalize شود.

EF table `RaatikDeskVersions`:
`Id uuid PK; Schema integer; AppId varchar(32); Platform varchar(32); Version varchar(32); Major integer; Minor integer; Patch integer; ReleaseDate timestamptz; DownloadUrl varchar(2048); SizeBytes bigint; Sha256 char(64); CreatedAt timestamptz; PublishedByUserId uuid`. PublishedBy scalar audit بدون FK/cascade تازه. unique `IX_RaatikDeskVersions_Platform_Version`؛ index latest بر Platform/Major/Minor/Patch؛ latest numeric descending، نه تاریخ. assembly discovery موجود؛ UnitOfWork.DbSet<T>، بدون DbSet property اضافه.

PublishResult record `(Guid Id,bool Created)` و response `{"id":"<uuid>","created":true|false}`؛ first201+Location exact-version GET، repeat200. retry برابر یعنی تمام DTO fieldها برابر، releaseDate پس از UTC normalization، URL دقیق string. هر اختلاف=>409؛ unique violation PostgreSQL23505 را با fetch existing و همین مقایسه حل کنید. uploader timestamp را از sidecar پایدار می‌خواند، نه DateTime.Now در هر retry.

| HTTP | JSON code | شرط |
|---|---|---|
|400|invalid_release|field/نسخه/hash/URL/size نامعتبر، GET malformed version|
|404|release_not_found|کاتالوگ خالی/نسخه موجود نیست|
|409|release_conflict|metadata متفاوت برای نسخهٔ موجود|
|401/403|auth middleware فعلی|ناشناس/فاقد permission؛ قالب auth قدیمی تغییر نکند|

GET200 فقط DTO، بدون Id/PublishedBy. size1..2147483648byte؛ sha256 دقیق64hex lowercase؛ releaseDate بیش از5دقیقه در آینده رد. URL HTTPS، host دقیق drive.raatik.com، port443/default، بدون userinfo/fragment، decoded path زیر `/download-private/raatikdesk-updates/`؛ segmentهای . و .. و slash/backslash encodeشده رد؛ query دقیقاً یک token غیرخالی؛ طول≤2048. capability URL کامل ذخیره و برای دانلود عمومی برگردد، log query ممنوع. API فایل publisher را fetch نمی‌کند.

## UP-C02 — ابزار انتشار، sidecar و نسخه

CLI نمونه فقط fixture، نه نسخهٔ مجاز انتشار:
```powershell
rtk dotnet run --project AutoFi.Acc.UpdateUploader -- D:\ReleaseFixture\RaatikDesk-2026.11.9-install.exe --product raatikdesk --metadata D:\ReleaseFixture\raatikdesk-release.json
```

`<zip-path>` بدون option همان رفتار اتوفای، شامل گارد `VerifyPackageSource` که `Main` پیش از هر کار صدا می‌زند؛ شاخهٔ `--product` پیش از آن گارد گرفته می‌شود و گارد برای بسته‌های اتوفای تغییر نمی‌کند (تست هر دو جهت). uploader واقعی برای تست هرگز اجرا نشود: واقعاً upload می‌کند. شاخهٔ جدید هر دو --product و --metadata را می‌خواهد؛ unknown/duplicate option، EXE بدون product =>exit2 قبل network. همهٔ فایل‌های RaatikDesk از chunked API بروند تا completion size/checksum موجود باشد؛ threshold اتوفای تغییر نکند. chunk32MiB، retry/delay فعلی uploader، timeout10min؛ SessionId/chunkIndex هنگام retry ثابت. fake delay در تست.

sidecar CI پیش از upload: `schema,appId,platform,version,releaseDate,sizeBytes,sha256,sourceCommit`؛ releaseDate زمان UTC بسته‌بندی نهایی، commit40hex. downloadUrl پس از upload اضافه، sourceCommit به DTO عمومی ارسال نشود. receipt در `<sidecar>.receipt.json` با ACL current user/SYSTEM/admin؛ metadata کامل ثابت برای retry registration. receipt credential ندارد اما capability URL دارد؛ gitignored و logنشده. تغییر sidecar/artifact بعد upload=>fail. اگر receipt موجود، همان DTO را retry؛ فایل دوباره upload نشود. این قاعده conflict زمان/لینک در retry را حل می‌کند.

envهای موجود `API_BASE_URL,DRIVE_BASE_URL,DRIVE_API_KEY,API_USERNAME,API_PASSWORD`؛ جدید `API_RAATIKDESK_VERSIONS_URL` و `DRIVE_RAATIKDESK_SITE` با defaultهای پلن. site دقیقraatikdesk-updates. در production host مقرر؛ fixture HTTP injection در تست، نه switch disableTLS. stdout فقط version/count/hash/status؛ secret/login response/URL کامل چاپ نشود. success0، runtime failure1، invalid CLI2.

Validate: PE machine0x8664، ProductName=RaatikDesk؛ مقایسهٔ نسخه روی سه جزء عددی اول FixedFileInfo (major/minor/patch) و روی رشتهٔ ProductVersion پس از حذف `+build` و `.0` پایانی (رشتهٔ runner از Flutter به شکل `X.Y.Z+build` و packer به شکل `X.Y.Z` است)؛ filename مطابقX.Y.Z؛ final packer و runner هر دو. runtime crate::VERSION=X.Y.Z؛ pubspec=X.Y.Z+buildNumber (buildNumber موجود مستقل). root Cargo، portable Cargo، workflow VERSION و resourceها همگی normalize و مقایسه شوند؛ نخستین نسخهٔ دارای به‌روزرسانی `2027.0.1` است.

`verify_release_version.py --version X.Y.Z --exe <packed> --runner <runner>` باید تمام sourceها/دوPE/runtime را کنترل کند؛ Python با argv list از PowerShell FileVersionInfo استفاده کند، بدون shell interpolation. اجرای runner --version فقط روی runner ساخته‌شدهٔ همان build job؛ uploader EXE ورودی دلخواه را برای version اجرا نکند. sourceCommit/sha/size sidecar از همان artifact نهایی، هیچ تغییر پس از hash.

UP-2 علاوه بر فایل‌های پلن، `raatik/generate_payload_manifest.py` و `raatik/test_payload_manifest.py` می‌سازد: در Release directory پیش از pack، `raatik-payload.json` با `schema:1,version,files:[{path,sizeBytes,sha256}]`. files همهٔ runtime-owned files موجود در Release به‌جز خود manifest؛ sort path ordinal، مسیر نسبی slash؛ config/history/secrets/user-data ممنوع. packed extraction hash با همین inventory تطبیق می‌شود.

## UP-C03 — state machine و FFI

wire نمونه:
```json
{"state":"idle","metadata":null,"receivedBytes":0,"installToken":null,"errorCode":null,"installationKind":"installed"}
```
installationKind=installed|msi؛ stateها `idle|checking|current|available|downloading|ready|blocked|applying|error`. applying به enum اولیه اضافه شود. metadata=DTO بدون `downloadUrl` (توکن دانلود دارد و به UI نمی‌رسد)؛ token UUIDv4 opaque در ready/blocked، وابسته به version/hash/path و فقط در process memory؛ restart invalidate و cache rehash. تمام fields حتی null حاضر باشند.

`UpdateService` در پروسهٔ UI اصلی تعاملی زندگی می‌کند، نه در سرویس ویندوز. auto-retry نشست‌ها (`src/raatik/retry.rs`) روی دانلود به‌روزرسانی اثر ندارد.

FFIهای UP-4 ثابت؛ state sync فقط clone کوتاه Mutex، mutation روی worker async. download job را آغاز و فوراً downloading می‌دهد؛ منتظر کل فایل نمی‌ماند. در process فقط یک job؛ درخواست هم‌زمان=>busy. cross-process download.lock در `Config::path("updates/v1/download.lock")` با exclusive LockFileEx تا پایان finalize؛ پنجرهٔ دوم busy و متن «به‌روزرسانی در پنجرهٔ دیگری در حال انجام است.».

| state/event | نتیجه | اقدام |
|---|---|---|
|idle/current + startup30s|checking یا قبلی|اگر آخرین موفق<24h، network ندارد؛ در idle نسخهٔ جدیدترِ ذخیره‌شده (پایین) available می‌شود|
|manual check و غیرbusy|checking|bypass24h|
|checking + no newer/404|current|timestamp موفق ثبت|
|checking + newer|available|فقط metadata|
|checking + failure|error؛ اگر نسخهٔ جدیدتری نشان داده می‌شد، همان state و metadata با errorCode تازه|About Retry؛ نسخهٔ جاری کار می‌کند|
|available + click|downloading|exact-version metadata recheck؛ byte stream|
|download verified|ready|token؛ apply خودکار ممنوع|
|download cancel|available|.part حذف، token=null|
|download failure|error|.part حذف، token=null|
|ready + apply active/unknown|blocked|فایل/token حفظ، بدون disconnect|
|blocked + idle|ready|کلیک جدید لازم|
|ready + click و preflight OK|applying|worker شروع|
|applying + denied/failure|ready با error یا error|artifact سالم=>ready؛ invalid=>invalidate|
|applying + success|relaunch|نسخهٔ runtime جدید کنترل|

cancel فقط downloading؛ applying=>busy، UI cancel ندارد. shutdown عادی download را cancel می‌کند؛ resume جزئی V1 نداریم، retry از0. leftover .part startup اجرا نمی‌شود و فقط هنگام retry همان job پاک می‌شود. `LocalConfig` key `raatik-update-last-check-utc-ms`؛ clock future/difference<0 یک check مجاز و پس از موفقیت reset. key `raatik-update-known-release`: JSON کامل و معتبرِ آخرین نسخهٔ جدیدتر؛ با available ذخیره و با current پاک شود؛ خواندن فقط در idle و با همان validation، و خراب یا نه‌جدیدتر = بی‌صدا نادیده. توکن دانلود دارد: هرگز در log، متن خطا یا state JSON نیاید. scheduler فقط main interactive، نه service/cm/remote child. Flutter poll state هر250ms در downloading و هر1000ms در blocked/applying؛ hidden/dispose timer متوقف شود، backend کار مستقل دارد.

## UP-C04 — network، cache و خطاها

reqwest builder با certificate validation و auto-redirect خاموش. connect10s، metadata total20s، download idle30s/total30min؛ cancel در هرchunk. metadata64KiB، artifact≤2GiB؛ بیش از declared size فوری متوقف، سپس equality و SHA256 کامل. metadata redirect cross-origin رد. artifact حداکثر3 HTTPS redirect؛ Location جدید query خودش را دارد؛ token فقط روی URL اصلی؛ Authorization/Cookie/License header ارسال نشود. مقصد DNS resolve، private/loopback/linklocal/unspecified/multicast IPv4/IPv6 رد؛ اتصال به همان public IPهای بررسی‌شده pin و TLS hostname check حفظ شود. insecure proxy bypass ممنوع؛ رفتار proxy معتبر موجود حفظ شود.

cache قالب `Config::path("updates/v1/<version>/<sha>/RaatikDesk-<version>-install.exe")`؛ فقط API-derived names. root ACL current user/SYSTEM/Admin full، بدون inherited other users؛ reparse رد. .part create_new، sync_all، hash، atomic rename. cache فقط به‌خاطر طول برابر معتبر نیست؛ rehash. invalid به suffix.invalid در همان directory quarantine بدون execute؛ retry فایل تازه.

| code | متن فارسی |
|---|---|
|network|ارتباط با سرور به‌روزرسانی برقرار نشد.|
|tls|اعتبار ارتباط با سرور تأیید نشد.|
|invalid_metadata|اطلاعات نسخهٔ جدید معتبر نیست.|
|not_newer|نسخهٔ جدیدتری موجود نیست.|
|download_failed|دریافت به‌روزرسانی کامل نشد.|
|hash_mismatch|صحت فایل به‌روزرسانی تأیید نشد؛ دوباره دریافت کنید.|
|busy|به‌روزرسانی در حال انجام است.|
|active_connections|برای نصب، ابتدا اتصال‌های فعال را پایان دهید.|
|state_unknown|وضعیت اتصال‌ها مشخص نیست؛ نصب انجام نشد.|
|invalid_token|فایل آمادهٔ نصب نیست؛ دوباره بررسی کنید.|
|uac_denied|اجازهٔ نصب داده نشد؛ نسخهٔ فعلی قابل استفاده است.|
|install_failed|نصب انجام نشد؛ نسخهٔ فعلی قابل استفاده است.|
|rollback_failed|بازگردانی کامل نشد؛ برنامه را نبندید و با پشتیبانی تماس بگیرید.|
|unsupported_installation|به‌روزرسانی این نوع نصب باید با بستهٔ نصب انجام شود.|

Rust variantها PascalCase همین codeها. install_failed فقط وقتی که چیزی تغییر نکرده یا rollback موفق بوده؛ ناموفق rollback_failed، هرگز success دروغی. cause فنی در log بدون credential/query؛ UI فقط متن بالا.

## UP-C05 — gate مشخص و صاحب قفل

UP-3 فایل `src/raatik/update_gate.rs` ایجاد کند:
`ConnectionLease`/`InstallLease` با owned Windows HANDLE؛ `acquire_connection_lease(scope:&UpdateScope)->Result<ConnectionLease,UpdateError>` و `try_acquire_install_lease(scope:&UpdateScope)->Result<InstallLease,UpdateError>`. UpdateScope=Installed{install_dir:PathBuf}. حالت portable وجود ندارد؛ پروسهٔ نصب‌نشده و build غیرویندوز هیچ lease نمی‌گیرد.

installed gate=`<canonical-install-dir>/.raatik-update-gate.lock`؛ نصب‌کننده (`install_me`، شامل نصب silent) می‌سازد، از جمله در نخستین manual upgrade؛ SYSTEM/Admin full، Builtin Users generic-read/synchronize، بدون user write/delete. reparse/owner/path نامعتبر یا gate مفقود در old install=>StateUnknown/manual first upgrade برای **نصب**، نه bypass. گیت مفقود یا نامعتبر هنگام پذیرش session (تصمیم Q2): session بدون lease پذیرفته و هشدار log می‌شود؛ فقط نصب رد می‌شود (state_unknown). نبودن یک فایل نباید پشتیبانی از راه دور را متوقف کند.

CreateFileW GENERIC_READ، share READ|WRITE بدون DELETE؛ offset0/length1. session LockFileEx FAIL_IMMEDIATELY بدون EXCLUSIVE؛ installer EXCLUSIVE|FAIL_IMMEDIATELY. هر lease handle جدا؛ conflict در install=>ActiveConnections، در session admission=>Busy/retryable؛ access/other failure=>StateUnknown. shared lease پیش از Client::start/inbound admission تا پایان transport؛ pending login هم نصب را block می‌کند. listener idle قفل ندارد. Remote/AuthenticatedForward/Connection ownerهای lifetime هستند.

**elevated worker خودش قفل نصب را می‌گیرد و تا پایان transaction زنده می‌ماند.** parent فقط preflight؛ انتقال قفل فرض نشود. session ممکن است هنگام UAC شروع شود؛ worker دوباره exclusive می‌گیرد و در conflict قبل هر توقف process/service خارج می‌شود. [Microsoft LockFileEx](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-lockfileex) توضیح می‌دهد مجوز lock به فرزند ارث نمی‌رسد؛ طراحی به inheritance متکی نیست و در close/crash kernel قفل را آزاد می‌کند.

IPC فقط protocol/status: `Data::RaatikUpdateStatus(Option<UpdateProtocolStatus>)`؛ struct `{protocol:u32=1,pid:u32,creation_time:u64,version:String,active_count:u32}`. قبل install از پروسهٔ server (تنها شنوندهٔ main IPC؛ نشست‌های ورودی) پاسخ protocol1 بخواهید؛ timeout2s/old server=>StateUnknown. پروسه‌های UI به IPC گوش نمی‌دهند؛ نشست‌های خروجی آن‌ها را قفل پوشش می‌دهد.

مجوز IPC (`authorize_windows_main_ipc_connection`): peer باید SYSTEM، یا در همان session، یا administrator elevated باشد **و** مسیر exe آن با exe سرور برابر باشد. پس query و worker فقط از exe نصب‌شده ممکن است؛ هیچ چیز اجراشده از پوشهٔ download یا stage نباید به آن وابسته باشد. تصمیم Q4: تست UP-3 این شرط را با listener، authorization و client واقعی ثابت می‌کند، ولی هر دو طرف در یک پروسهٔ بدون elevation هستند؛ worker با دسترسی مدیر در برابر service واقعی SYSTEM فقط با ردیف U1 مالک بررسی می‌شود. process path نامرتبط terminate نشود. first manual upgrade همهٔ سرویس/UI قدیمی را restart می‌کند تا gate-aware شوند.

## UP-C06 — handoff امن و transaction نصب

UP-3 فایل `src/raatik/update_install.rs` ایجاد کند. downloaded user-writable packer مستقیماً با UAC اجرا نشود. ترتیب غیرقابل تغییر:

1. UI apply(token)؛ backend preflight. ShellExecuteEx runas فقط روی **EXE نصب‌شدهٔ فعلی مورداعتماد** با argv `--raatik-apply <requestUuid> <version> <initiatorPid> <initiatorCreationTime>`. path از install info canonical، نه Flutter. quoting با helper Windows، نه cmd /c.
2. worker elevated بودن، initiator PID+creation-time/SID را validate و metadata نسخهٔ دقیق را از API دوباره fetch کند. source cache با user-token KnownFolder initiator و قالب C04 resolve، نه path از args.
3. admin stage=`<install-dir>/.raatik-updates/<requestUuid>/` با SYSTEM/Admin-only ACL. source بدون reparse با read/deny-write-delete open، به stage copy، size/hash طبق API revalidate. staged packer handle denying modification/deletion تا پایان اجرای آن نگه داشته شود.
4. staged packer با گزینهٔ جدید `--raatik-extract-only <stage>/payload` اجرا شود؛ در `libs/portable/src/main.rs`: فقط elevated، destination admin-owned زیر stage معتبر و تازه/empty، reject absolute/traversal/reparse entry، cached extraction کنار گذاشته شود، **runner اجرا نشود**. exit0 فقط extraction. MD5 cache قبلی معیار امنیت نیست.
5. worker runner brand/version/x64 و تمام فایل‌های `raatik-payload.json` را hash کند؛ unexpected/missing file=>fail. hash فایل download به packed EXE مربوط است، نه unpacked runner.
6. اکنون exclusive InstallLease + protocol check C05. active/unknown=>بدون kill/copy خروج، ready+error. worker خودش guard را تا آخر نگه می‌دارد.
7. پیش از هر توقف، مقدار `stop-service` از server با IPC خوانده شود (نامعلوم = تنظیم‌نشده). backup همهٔ target files که overwrite می‌شوند و registry version values؛ checksummed inventory و atomic `transaction.json` phase=prepared. paths فقط داخل install-dir؛ unknown extras پاک نشوند. backup/disk failure=>abort پیش از توقف.
8. service با SCM stop و30s wait (server فرزند آن است)؛ failure=>اجرای دوبارهٔ service و abort. سپس فقط PID+creation-time تأییدشدهٔ همین install، جز worker، پس از flush history بسته شوند؛ timeout15s. راه بستن tray/UI (تصمیم Q1): فقط با lease انحصاری و active_count=0؛ برنامه‌های خود ما (exe نصب‌شده، برنامهٔ کمکی صفحهٔ حریم خصوصی و فایل‌های زیر `.raatik-updates`) با مسیر image پیدا و با handle نگه داشته می‌شوند، `WM_CLOSE` می‌گیرند و پس از ۱۵ ثانیه فقط باقی‌مانده‌ها از روی همان handle بسته می‌شوند، هرگز با نام. هر abort پس از توقف، service را دوباره running می‌کند؛ جز وقتی `stop-service=Y` است و service پیش از شروع ثبت‌نشده یا متوقف بوده. script عمومی update_me با taskkill /IM در این flow استفاده نشود.
9. `apply_verified_payload(payload:&Path,target:&Path,lease:&InstallLease)->Result<(),UpdateError>`: manifest files با temp sibling؛ فایل قدیمی ابتدا در همان volume تغییر نام داده می‌شود (rename-aside) و سپس temp به نام اصلی rename می‌شود، چون worker خودش از exe و DLLهای همین پوشه اجراست و overwrite فایل در حال اجرا در ویندوز ممکن نیست (فایل کنارگذاشته بعداً یا در reboot پاک شود). پس از تعویض exe، مسیر image پروسهٔ worker دیگر با مسیر نصب برابر نیست؛ تمام IPC با server باید پیش از این مرحله انجام شده باشد. journal؛ journal قبل هر overwrite و completion پس از آن. old file اول delete نشود؛ created files در journal ثبت. registry version فقط بعد تمام copyها. driver/printer install تازه در update خودکار انجام نشود.
10. failure=>rollback journal reverse، registry restore، hash verification، سپس service طبق قاعدهٔ گام ۱۱ (running، جز `stop-service=Y`)؛ موفق=>InstallFailed، ناموفق=>RollbackFailed. profile/history هیچ‌گاه target transaction نیست.
11. success=>journal committed؛ **transaction همیشه با service در حال اجرا تمام می‌شود**، حتی اگر پیش از به‌روزرسانی stopped یا START_PENDING بوده (برخلاف `update_me` upstream که فقط service از قبل RUNNING را start می‌کند)؛ اگر registration ندارد ساخته شود؛ تنها استثنا `stop-service=Y` (کاربر service را عمداً حذف کرده): نه ساخته و نه start می‌شود. service پیش از launch رابط start و running تأیید شود (گیت صفحهٔ اصلی پس از 60s بی‌پاسخی failed/Retry نشان می‌دهد). سپس main/tray قبلی با user/session اصلی launch؛ main نصب‌شده با `--raatik-ready-pipe <pipe> --raatik-request <uuid>` اجرا می‌شود و `core_main` این دو را پیش از هر پردازش دیگر مصرف و حذف می‌کند (پنجرهٔ باز دیگری نباید باشد، وگرنه runner فقط آن را جلو می‌آورد). READY version handshake≤15s؛ mismatch/timeout=>rollback و launch قدیم. فقط known child تازه که هنوز gate مانع session آن است قابل close؛ process ناشناخته kill نشود.
12. پس از READY/version validation، lease آزاد؛ startup جدید تا آن لحظه session نمی‌پذیرد. stage/backup تا update بعدی حفظ؛ فقط committed قبلی cleanup، نه تاریخچه. نتیجه در journal و private response pipe.

pipe=`\\.\pipe\RaatikDesk.Update.<requestUuid>`، ACL initiator/SYSTEM/Admin، local-only. messages≤4096byte JSON `{requestId,stage,code,version}`؛ peer PID با GetNamedPipeClientProcessId و creation-time known child validate. نه path نه command روی pipe. قبل mutation timeout120s؛ هر progress معتبر deadline را تمدید می‌کند؛ timeout نباید worker وسط transaction را kill کند. READY از child شناخته‌شده با version/pid؛ core_main startup branch باید آن را ارسال کند.

قطع برق وسط چند فایل atomic کل‌نصب نیست. journal+backup حفظ؛ اجرای مجدد همان worker/request با phase غیرcommitted ابتدا rollback (و service طبق گام ۱۱) و سپس توقف کار، نه شروع نصب تازه. اگر main قابل اجرا نیست، manual installer و backup مسیر recovery است. fault test kill worker پس از هر overwrite الزامی؛ تا اثبات recovery native release پذیرفته نیست. ادعای تضمین کامل در قطع برق ممنوع.

### MSI و bypass

MSI: installationKind=msi؛ banner/نسخه قابل مشاهده، download/apply disabled با unsupported_installation؛ migrate MSI نداریم.

updater خود upstream استفاده نمی‌شود: در 1.5.5 فقط metadata امضاشده با کلید upstream از `github.com/rustdesk` را می‌پذیرد و `main_set_common` فقط برای artifact تأییدشده به همان راه `update-me` را قبول می‌کند. `update_to_verified`، `VERIFIED_UPDATE_ARTIFACT` و `update_me` صدا زده نشوند؛ هر دو گیت custom client (`updater.rs::check_update` و `common.rs::check_software_update`) بسته بمانند. برای custom Windows، `download-new-version` و `update-me` در `flutter_ffi` اجرا نشوند؛ new UI فقط token flow؛ scheduler دوم/autoapply upstream نباشد. command legacy `--update` از FFI جدید reachable نیست. legacy invocation direct باید از همان trusted-source/metadata validation عبور کند یا با UnsupportedInstallation خارج شود؛ انتخاب قطعی V1: reject direct custom --update، manual installer --install مسیر مستقل موجود دارد.

## UP-C08 — مثال UI، تست، ورودی release

```text
current2026.11.8 → latest2026.11.9
نسخهٔ جدید موجود است [به‌روزرسانی]
click → دریافت به‌روزرسانی، progress [لغو]
verified → آمادهٔ نصب [نصب و راه‌اندازی دوباره]
active → برای نصب، ابتدا اتصال‌های فعال را پایان دهید. [disabled]
idle → enabled، بدون نصب
new click → applying → service running → READY2026.11.9 → همان profile/history
```

English: A new version is available / Update / Downloading update / Cancel / Install and restart. Error English fallback label انسانی از همان code، code خام روی UI نمایش داده نشود.

فایل‌های اضافه قطعی: UP-2 generate_payload_manifest.py/test_payload_manifest.py؛ UP-3 update_gate.rs/update_install.rs و update_tests، core_main CLI، ipc status/READY، packer (`libs/portable/src/main.rs`) extract-only؛ platform/windows فقط reuse helperهای explicit args. کد حسابداری/Domain/مجوز AutoFi تغییر نمی‌کند.

تست افزوده: receipt retry با timestamp ثابت؛ releaseDate conflict؛ gate دوprocess؛ session during UAC؛ old process no-protocol؛ backup failure before stop؛ rollback پس از Nامینoverwrite؛ poisoned extraction cache؛ unexpected payload؛ pipe spoof؛ READY timeout؛ service stopped پیش از update→running پس از آن؛ `stop-service=Y`→بدون service؛ main-IPC مجوز worker؛ MSI/generic FFI bypass. موارد native (به‌روزرسانی هنگام session، رد UAC، دانلود ناقص/دست‌کاری‌شده، ماندن داده‌ها) را اجراکننده اجرا نمی‌کند و در check list مالک `not-run` می‌مانند. هرکدام failure/expected از جدول‌ها، نه انتخاب پیاده‌ساز.

نسخه‌های2026.11.8/2026.11.9 نمونه‌اند. production version، source commit، publishing account و secret موجود **ورودی release از مالک/محیط** هستند؛ ایجنت انتخاب/حدس نمی‌کند. implementation و fixture QA مستقل انجام می‌شوند، publish تا فراهم‌شدن ورودی‌ها اجرا نشود. host/site/protocol/product تصمیم باز ندارند.
