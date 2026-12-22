import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_hbb/raatik/home/home_layout.dart';
import 'package:flutter_hbb/raatik/navigation/app_shell.dart';
import 'package:flutter_hbb/raatik/update/update_controller.dart';
import 'package:flutter_hbb/raatik/update/update_panel.dart';
import 'package:flutter_test/flutter_test.dart';

import 'raatik_test_app.dart';

/// The real Persian texts, so a missing key or a changed wording fails here.
final Map<String, String> _fa = {
  for (final m in RegExp(r'^\s*\("((?:[^"\\]|\\.)*)", "((?:[^"\\]|\\.)*)"\),',
          multiLine: true)
      .allMatches(File('../src/lang/fa.rs').readAsStringSync()))
    m.group(1)!: m.group(2)!,
};

String _tr(String key) => _fa[key] ?? (throw StateError('no fa text: $key'));

class _Backend implements RaatikUpdateBackend {
  _Backend([Map<String, dynamic>? initial]) : json = initial ?? _state('idle');

  Map<String, dynamic> json;
  final checks = <bool>[];
  final downloads = <String>[];
  final applies = <String>[];
  var cancels = 0;
  var reads = 0;
  void Function()? onCheck;

  /// The answer to a check waits for this.
  Completer<void>? checking;
  void Function()? onDownload;
  void Function()? onApply;

  @override
  Future<String> check(bool force) async {
    checks.add(force);
    await checking?.future;
    onCheck?.call();
    return jsonEncode(json);
  }

  @override
  Future<String> download(String version) async {
    downloads.add(version);
    onDownload?.call();
    return jsonEncode(json);
  }

  @override
  String state() {
    reads++;
    return jsonEncode(json);
  }

  @override
  Future<void> cancel() async => cancels++;

  @override
  Future<void> apply(String token) async {
    applies.add(token);
    onApply?.call();
  }
}

Map<String, dynamic> _state(
  String state, {
  String? version,
  int received = 0,
  String? token,
  String? error,
  String kind = 'installed',
}) =>
    {
      'state': state,
      'metadata': version == null
          ? null
          : {'version': version, 'sizeBytes': 1000},
      'receivedBytes': received,
      'installToken': token,
      'errorCode': error,
      'installationKind': kind,
    };

Map<String, dynamic> _available() => _state('available', version: '2027.0.2');
Map<String, dynamic> _ready({String? error}) => _state('ready',
    version: '2027.0.2', received: 1000, token: 'tok', error: error);
Map<String, dynamic> _blocked(String error) => _state('blocked',
    version: '2027.0.2', received: 1000, token: 'tok', error: error);

const _update = 'به‌روزرسانی';
const _install = 'نصب و راه‌اندازی دوباره';
const _cancel = 'لغو';
const _retry = 'تلاش مجدد';
const _checkNow = 'بررسی به‌روزرسانی';
const _newVersion = 'نسخهٔ جدید موجود است';
const _activeText = 'برای نصب، ابتدا اتصال‌های فعال را پایان دهید.';

Future<RaatikUpdateController> _pump(
  WidgetTester tester,
  _Backend backend, {
  bool about = false,
  Size size = const Size(800, 600),
  TextScaler textScaler = const TextScaler.linear(1),
  ValueNotifier<bool>? visible,
}) async {
  final controller = RaatikUpdateController(backend);
  addTearDown(controller.dispose);
  await tester.binding.setSurfaceSize(size);
  addTearDown(() => tester.binding.setSurfaceSize(null));
  final panel = RaatikUpdatePanel(
    controller: controller,
    tr: _tr,
    about: about,
    currentVersion: '2027.0.1',
  );
  await tester.pumpWidget(testApp(
    ValueListenableBuilder<bool>(
      valueListenable: visible ?? ValueNotifier(true),
      builder: (_, shown, __) => RaatikPageVisibility(
        visible: shown,
        child: SingleChildScrollView(child: panel),
      ),
    ),
    size: size,
    textScaler: textScaler,
  ));
  await tester.pump();
  return controller;
}

ButtonStyleButton _button(WidgetTester tester, String label) =>
    tester.widget<ButtonStyleButton>(find.ancestor(
      of: find.text(label),
      matching: find.byWidgetPredicate((w) => w is ButtonStyleButton),
    ));

void main() {
  testWidgets('available_shows_owner_copy', (tester) async {
    await _pump(tester, _Backend(_available()));
    expect(find.text(_newVersion), findsOneWidget);
    expect(find.text(_update), findsOneWidget);
    expect(find.textContaining('2027.0.2'), findsOneWidget);
    expect(find.text(_install), findsNothing);
  });

  testWidgets('nothing is shown without a newer version', (tester) async {
    for (final state in [
      _state('idle'),
      _state('checking'),
      _state('current'),
      _state('error', error: 'network'),
      _state('idle', error: 'unsupported_installation'),
    ]) {
      await _pump(tester, _Backend(state));
      expect(find.byType(Text), findsNothing, reason: '$state');
      await tester.pumpWidget(const SizedBox());
    }
  });

  testWidgets('startup_metadata_only', (tester) async {
    final backend = _Backend();
    backend.onCheck = () => backend.json = _available();
    final controller = await _pump(tester, backend);
    controller.scheduleStartupCheck();
    controller.scheduleStartupCheck();
    await tester.pump(const Duration(seconds: 29));
    expect(backend.checks, isEmpty);
    await tester.pump(const Duration(seconds: 1));
    await tester.pump();
    expect(backend.checks, [false]);
    expect(find.text(_newVersion), findsOneWidget);
    await tester.pump(const Duration(minutes: 5));
    expect(backend.checks, [false]);
    expect(backend.downloads, isEmpty);
    expect(backend.applies, isEmpty);
  });

  testWidgets('the message of a rolled back update survives the start check',
      (tester) async {
    final backend = _Backend(_state('error', error: 'install_failed'));
    final controller = await _pump(tester, backend);
    controller.scheduleStartupCheck();
    await tester.pump(const Duration(seconds: 31));
    expect(backend.checks, isEmpty);
    expect(find.text('نصب انجام نشد؛ نسخهٔ فعلی قابل استفاده است.'),
        findsOneWidget);
  });

  testWidgets('download_never_auto_applies', (tester) async {
    final backend = _Backend(_available());
    backend.onDownload = () => backend.json =
        _state('downloading', version: '2027.0.2', received: 250);
    await _pump(tester, backend);
    await tester.tap(find.text(_update));
    await tester.pump();
    expect(backend.downloads, ['2027.0.2']);
    expect(find.text('دریافت به‌روزرسانی'), findsOneWidget);
    expect(find.textContaining('25%'), findsOneWidget);
    backend.json = _ready();
    await tester.pump(const Duration(milliseconds: 250));
    expect(find.text('آمادهٔ نصب'), findsOneWidget);
    expect(find.text(_install), findsOneWidget);
    await tester.pump(const Duration(seconds: 60));
    expect(backend.applies, isEmpty);
  });

  testWidgets('session_blocks_apply', (tester) async {
    final backend = _Backend(_ready());
    backend.onApply = () {
      backend.json = _blocked('active_connections');
      throw 'FfiException(RESULT_ERROR, active_connections, null)';
    };
    await _pump(tester, backend);
    await tester.tap(find.text(_install));
    await tester.pump();
    expect(backend.applies, ['tok']);
    expect(find.text(_activeText), findsOneWidget);
    expect(_button(tester, _install).onPressed, isNull);
    await tester.tap(find.text(_install), warnIfMissed: false);
    await tester.pump(const Duration(seconds: 5));
    expect(backend.applies, ['tok']);
    expect(backend.cancels, 0);
  });

  testWidgets('idle_requires_new_click', (tester) async {
    final backend = _Backend(_blocked('active_connections'));
    await _pump(tester, backend);
    expect(_button(tester, _install).onPressed, isNull);
    backend.json = _ready();
    await tester.pump(const Duration(seconds: 1));
    expect(find.text(_activeText), findsNothing);
    expect(_button(tester, _install).onPressed, isNotNull);
    await tester.pump(const Duration(seconds: 60));
    expect(backend.applies, isEmpty);
    await tester.tap(find.text(_install));
    await tester.pump();
    expect(backend.applies, ['tok']);
  });

  testWidgets('applying has no button and ends with the refusal of Windows',
      (tester) async {
    final backend = _Backend(_ready());
    backend.onApply =
        () => backend.json = _state('applying', version: '2027.0.2');
    await _pump(tester, backend);
    await tester.tap(find.text(_install));
    await tester.pump();
    expect(find.text(_install), findsNothing);
    expect(find.text(_cancel), findsNothing);
    backend.json = _ready(error: 'uac_denied');
    await tester.pump(const Duration(seconds: 1));
    expect(
        find.text('اجازهٔ نصب داده نشد؛ نسخهٔ فعلی قابل استفاده است.'),
        findsOneWidget);
    expect(_button(tester, _install).onPressed, isNotNull);
  });

  testWidgets('cancel_preserves_app', (tester) async {
    final backend =
        _Backend(_state('downloading', version: '2027.0.2', received: 10));
    await _pump(tester, backend);
    await tester.tap(find.text(_cancel));
    await tester.pump();
    expect(backend.cancels, 1);
    backend.json = _available();
    await tester.pump(const Duration(milliseconds: 250));
    expect(find.text(_update), findsOneWidget);
    expect(backend.applies, isEmpty);
    final reads = backend.reads;
    await tester.pump(const Duration(seconds: 10));
    expect(backend.reads, reads, reason: 'no polling when nothing changes');
  });

  testWidgets('offline_retry after a failed download', (tester) async {
    final backend = _Backend(
        _state('error', version: '2027.0.2', error: 'download_failed'));
    backend.onDownload = () => backend.json =
        _state('downloading', version: '2027.0.2');
    await _pump(tester, backend);
    expect(find.text('دریافت به‌روزرسانی کامل نشد.'), findsOneWidget);
    await tester.tap(find.text(_retry));
    await tester.pump();
    expect(backend.downloads, ['2027.0.2']);
    expect(find.text(_cancel), findsOneWidget);
  });

  testWidgets('offline_retry of a check in About', (tester) async {
    final backend = _Backend(_state('error', error: 'network'));
    await _pump(tester, backend, about: true);
    expect(find.text('ارتباط با سرور به‌روزرسانی برقرار نشد.'),
        findsOneWidget);
    backend.onCheck = () => backend.json = _state('current');
    await tester.tap(find.text(_retry));
    await tester.pump();
    expect(backend.checks, [true]);
    expect(find.text('همین حالا آخرین نسخه را دارید.'), findsOneWidget);
  });

  testWidgets('an old error is gone while a new check runs', (tester) async {
    const text = 'ارتباط با سرور به‌روزرسانی برقرار نشد.';
    final backend = _Backend(_state('error', error: 'network'));
    await _pump(tester, backend, about: true);
    expect(find.text(text), findsOneWidget);
    backend.checking = Completer();
    await tester.tap(find.text(_retry));
    await tester.pump();
    expect(find.text(_tr('Checking for a new version...')), findsOneWidget);
    expect(find.text(text), findsNothing);
    backend.checking!.complete();
    await tester.pump();
    expect(find.text(text), findsOneWidget);
  });

  testWidgets('About shows the version and its check ignores the daily limit',
      (tester) async {
    final backend = _Backend();
    backend.onCheck = () => backend.json = _available();
    await _pump(tester, backend, about: true);
    expect(find.textContaining('2027.0.1'), findsOneWidget);
    await tester.tap(find.text(_checkNow));
    await tester.pump();
    expect(backend.checks, [true]);
    expect(find.text(_update), findsOneWidget);
    expect(backend.downloads, isEmpty);
  });

  testWidgets('MSI gets an explanation instead of actions', (tester) async {
    const text = 'به‌روزرسانی این نوع نصب باید با بستهٔ نصب انجام شود.';
    final backend = _Backend(
        _state('available', version: '2027.0.2', kind: 'msi'));
    for (final about in [false, true]) {
      await _pump(tester, backend, about: about);
      expect(find.text(text), findsOneWidget);
      expect(find.text(_update), findsNothing);
      expect(find.text(_install), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }
    await _pump(
        tester, _Backend(_state('idle', error: 'unsupported_installation')),
        about: true);
    expect(find.text(text), findsOneWidget);
    expect(find.text(_checkNow), findsNothing);
  });

  testWidgets('a failed rollback offers nothing to press', (tester) async {
    await _pump(tester, _Backend(_state('error', error: 'rollback_failed')));
    expect(
        find.text(
            'بازگردانی کامل نشد؛ برنامه را نبندید و با پشتیبانی تماس بگیرید.'),
        findsOneWidget);
    expect(find.byWidgetPredicate((w) => w is ButtonStyleButton), findsNothing);
  });

  testWidgets('another window that downloads is named', (tester) async {
    final backend = _Backend(_available());
    backend.onDownload = () => throw 'FfiException(RESULT_ERROR, busy, null)';
    await _pump(tester, backend);
    await tester.tap(find.text(_update));
    await tester.pump();
    expect(find.text('به‌روزرسانی در پنجرهٔ دیگری در حال انجام است.'),
        findsOneWidget);
  });

  testWidgets('polling stops while the page is hidden and after removal',
      (tester) async {
    final visible = ValueNotifier(true);
    final backend = _Backend(_state('downloading', version: '2027.0.2'));
    await _pump(tester, backend, visible: visible);
    var reads = backend.reads;
    await tester.pump(const Duration(seconds: 1));
    expect(backend.reads, greaterThan(reads));
    visible.value = false;
    await tester.pump();
    reads = backend.reads;
    await tester.pump(const Duration(seconds: 5));
    expect(backend.reads, reads);
    visible.value = true;
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(backend.reads, greaterThan(reads));
    await tester.pumpWidget(const SizedBox());
    reads = backend.reads;
    await tester.pump(const Duration(seconds: 5));
    expect(backend.reads, reads);
  });

  testWidgets('the keyboard reaches and presses Update', (tester) async {
    final backend = _Backend(_available());
    await _pump(tester, backend);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(backend.downloads, ['2027.0.2']);
  });

  testWidgets('every state fits 480x680 right to left with 44px targets',
      (tester) async {
    for (final state in [
      _available(),
      _state('downloading', version: '2027.0.2', received: 500),
      _ready(error: 'install_failed'),
      _blocked('state_unknown'),
      _state('applying', version: '2027.0.2'),
      _state('error', version: '2027.0.2', error: 'hash_mismatch'),
      _state('error', error: 'rollback_failed'),
      _state('available', version: '2027.0.2', kind: 'msi'),
    ]) {
      for (final about in [false, true]) {
        await _pump(tester, _Backend(state),
            about: about,
            size: const Size(480, 680),
            textScaler: const TextScaler.linear(1.3));
        expect(tester.takeException(), isNull, reason: '$state about=$about');
        for (final button in find
            .byWidgetPredicate((w) => w is ButtonStyleButton)
            .evaluate()) {
          expect(button.size!.height, greaterThanOrEqualTo(44));
        }
        await tester.pumpWidget(const SizedBox());
      }
    }
  });

  testWidgets('the home page keeps the update usable while it is gated',
      (tester) async {
    await tester.pumpWidget(testApp(
      const RaatikHomeLayout(
        serviceGate: SizedBox(height: 40),
        receivePanel: SizedBox(height: 100),
        connectPanel: SizedBox(height: 100),
        blocked: true,
        updateBanner: SizedBox(key: Key('banner'), height: 40),
      ),
    ));
    expect(find.byKey(const Key('banner')), findsOneWidget);
    expect(
        find.ancestor(
            of: find.byKey(const Key('banner')),
            matching: find.byKey(const ValueKey('raatik-panels-gate'))),
        findsNothing);
  });
}
