# نمونهٔ مصرف قرارداد

اسامی fixture/spy فقط تست‌اند؛ application implementation در این پوشه وجود ندارد.

## API retry — W Features/RaatikDeskVersionTests.cs

```csharp
var first = await publisher.PostAsJsonAsync("/api/raatikdesk-versions", release);
Assert.Equal(HttpStatusCode.Created, first.StatusCode);
var retry = await publisher.PostAsJsonAsync("/api/raatikdesk-versions", release);
Assert.Equal(HttpStatusCode.OK, retry.StatusCode);
var conflict = await publisher.PostAsJsonAsync(
    "/api/raatikdesk-versions", release with { SizeBytes = release.SizeBytes + 1 });
Assert.Equal(HttpStatusCode.Conflict, conflict.StatusCode);
var latest = await anonymous.GetFromJsonAsync<RaatikDeskVersionDto>(
    "/api/Updates/raatikdesk/latest");
Assert.Equal(release.Version, latest!.Version);
Assert.Equal(release.Sha256, latest.Sha256);
```
release از metadata fixture؛ publisher client با UpdaterVersions.Manage و anonymous بدون auth از host تست UP-1، نه production.

## یادداشت — flutter/test/raatik_history_test.dart

```dart
await tester.tap(find.byKey(const ValueKey('note-11111111-1111-4111-8111-111111111111')));
await tester.pumpAndSettle();
await tester.enterText(find.byKey(const ValueKey('history-note-input')), 'متن آزمایشی');
await tester.tap(find.byKey(const ValueKey('history-note-cancel')));
await tester.pumpAndSettle();
expect(fake.saveCalls, isEmpty);
```
FakeHistoryRepository در همین test implements query/get/saveNote با counters و fixture records. کلیدهای widget الزامی: history-page، history-search، history-date-filter، history-prev، history-next، note-<recordUUID>، history-note-input، history-note-save، history-note-cancel.

```rust
let saved = store.save_note(&id, 0, "پیگیری فردا").unwrap();
assert_eq!(saved.note_revision, 1);
assert!(matches!(store.save_note(&id, 0, "متن قدیمی"), Err(HistoryError::NoteConflict)));
assert_eq!(store.get(&id).unwrap().note, "پیگیری فردا");
```
unwrap فقط در تست.

## دانلود رضایت به نصب نیست — flutter/test/raatik_update_test.dart

```dart
fake.emit(fixtures.ready);
await tester.pump(const Duration(seconds: 60));
expect(fake.applyCalls, isEmpty);
await tester.tap(find.byKey(const ValueKey('raatik-update-apply')));
await tester.pump();
expect(fake.applyCalls, [fixtures.ready.installToken]);
```
کلیدهای UI: raatik-update-banner/check/download/cancel/apply/error. fake backend notify می‌دهد؛ blocked tap callback ندارد.

## قفل واقعی دو پردازش

```text
A shared lease success
B exclusive lease -> ActiveConnections
A release
B exclusive success
C shared -> Busy/retryable
B crashes
C retries after kernel release -> success
```
deadline5s، fail با علت؛ real child process و temp scope لازم، Mutex fake کافی نیست.

## تصویر

```dart
final fit = fitRemoteViewport(const Size(1000, 600), const Size(1920, 1080))!;
expect(fit.scale, closeTo(0.5208333333333334, 1e-9));
expect(fit.offset, const Offset(0, 18.75));
final remote = (const Offset(500, 300) - fit.offset) / fit.scale;
expect(remote.dx, closeTo(960, 1e-6));
expect(remote.dy, closeTo(540, 1e-6));
```
تست input-model و DPI native جدا لازم‌اند؛ این مثال رفع مسئلهٔ واقعی را اثبات نمی‌کند.
