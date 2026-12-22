import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_hbb/models/svc_status.dart';
import 'package:flutter_hbb/raatik/home/service_gate.dart';
import 'package:flutter_hbb/raatik/theme/app_theme.dart';

const _faCopy = RaatikServiceGateCopy(
  stoppedTitle: 'سرویس اجرا نشده',
  startLabel: 'اجرای سرویس',
  startingLabel: '...در حال برقراری ارتباط با سرور',
  readyLabel: 'آماده به کار',
  failedTitle: 'ناموفق',
  retryBody: 'تلاش مجدد',
);

Widget _wrap(Widget child) => MaterialApp(
      theme: buildRaatikLightTheme(),
      home: Scaffold(body: child),
    );

void main() {
  group('deriveRaatikServicePhase', () {
    test('stopped wins over stale SvcStatus.ready', () {
      expect(
        deriveRaatikServicePhase(
          stopped: true,
          osServiceRunning: true,
          status: SvcStatus.ready,
          startPending: false,
          error: null,
        ),
        RaatikServicePhase.stopped,
      );
    });

    test('failed when error is set and service is not stopped', () {
      expect(
        deriveRaatikServicePhase(
          stopped: false,
          osServiceRunning: true,
          status: SvcStatus.notReady,
          startPending: false,
          error: 'timeout',
        ),
        RaatikServicePhase.failed,
      );
    });

    test('starting while start is pending', () {
      expect(
        deriveRaatikServicePhase(
          stopped: false,
          osServiceRunning: true,
          status: SvcStatus.notReady,
          startPending: true,
          error: null,
        ),
        RaatikServicePhase.starting,
      );
    });

    test('connecting when pending and status is connecting', () {
      expect(
        deriveRaatikServicePhase(
          stopped: false,
          osServiceRunning: true,
          status: SvcStatus.connecting,
          startPending: true,
          error: null,
        ),
        RaatikServicePhase.connecting,
      );
    });

    test('ready only when status is ready and service is not stopped', () {
      expect(
        deriveRaatikServicePhase(
          stopped: false,
          osServiceRunning: true,
          status: SvcStatus.ready,
          startPending: false,
          error: null,
        ),
        RaatikServicePhase.ready,
      );
    });

    test('OS service down blocks even when the network status says ready', () {
      expect(
          deriveRaatikServicePhase(
              stopped: false,
              osServiceRunning: false,
              status: SvcStatus.ready,
              startPending: false,
              error: null),
          RaatikServicePhase.stopped);
    });

    test('pressing start while the OS service is down shows starting', () {
      expect(
          deriveRaatikServicePhase(
              stopped: false,
              osServiceRunning: false,
              status: SvcStatus.notReady,
              startPending: true,
              error: null),
          RaatikServicePhase.starting);
    });

    test('a declined UAC prompt or a start timeout shows failed, not ready',
        () {
      expect(
          deriveRaatikServicePhase(
              stopped: false,
              osServiceRunning: false,
              status: SvcStatus.ready,
              startPending: false,
              error: 'timeout'),
          RaatikServicePhase.failed);
    });

    test('running service keeps the existing behaviour', () {
      expect(
          deriveRaatikServicePhase(
              stopped: false,
              osServiceRunning: true,
              status: SvcStatus.ready,
              startPending: false,
              error: null),
          RaatikServicePhase.ready);
    });

    test(
        'running service whose server is not reachable yet shows connecting, not stopped',
        () {
      expect(
          deriveRaatikServicePhase(
              stopped: false,
              osServiceRunning: true,
              status: SvcStatus.notReady,
              startPending: false,
              error: null),
          RaatikServicePhase.connecting);
    });

    test('a failed start is dropped once the service comes up', () {
      String? keep(
              {required bool wasRunning,
              required bool running,
              required SvcStatus status}) =>
          raatikRetainedStartError('timeout',
              wasRunning: wasRunning, running: running, status: status);

      expect(
          keep(wasRunning: false, running: false, status: SvcStatus.ready),
          'timeout');
      expect(
          keep(wasRunning: false, running: true, status: SvcStatus.notReady),
          isNull);
      expect(keep(wasRunning: true, running: true, status: SvcStatus.ready),
          isNull);
      expect(
          keep(
              wasRunning: true, running: true, status: SvcStatus.connecting),
          isNull);
      expect(keep(wasRunning: true, running: true, status: SvcStatus.notReady),
          'timeout');
    });
  });

  group('service coming up', () {
    RaatikServicePhase phase({
      bool stopped = false,
      bool starting = false,
      Duration sinceOpen = const Duration(minutes: 1),
      bool startPending = false,
      String? error,
    }) =>
        deriveRaatikServicePhase(
          stopped: stopped,
          osServiceRunning: false,
          osServiceComingUp:
              raatikServiceComingUp(starting: starting, sinceOpen: sinceOpen),
          status: SvcStatus.notReady,
          startPending: startPending,
          error: error,
        );

    test('START_PENDING shows connecting, not stopped', () {
      expect(phase(starting: true), RaatikServicePhase.connecting);
      expect(phase(), RaatikServicePhase.stopped);
    });

    test('the first 10 seconds show connecting, then stopped', () {
      expect(phase(sinceOpen: const Duration(seconds: 9)),
          RaatikServicePhase.connecting);
      expect(phase(sinceOpen: const Duration(seconds: 10)),
          RaatikServicePhase.stopped);
    });

    test('stop-service is shown as stopped from the first second', () {
      expect(phase(stopped: true, starting: true, sinceOpen: Duration.zero),
          RaatikServicePhase.stopped);
    });

    test('with stop-service a pressed start and its failure are shown', () {
      expect(phase(stopped: true, startPending: true),
          RaatikServicePhase.starting);
      expect(
          phase(stopped: true, error: 'timeout'), RaatikServicePhase.failed);
    });
  });

  group('raatikUnreachableFor', () {
    const second = Duration(seconds: 1);
    Duration poll(
      Duration soFar, {
      bool stopped = false,
      bool running = true,
      bool startPending = false,
      SvcStatus status = SvcStatus.notReady,
      Duration sinceLastPoll = second,
    }) =>
        raatikUnreachableFor(soFar,
            stopped: stopped,
            osServiceRunning: running,
            startPending: startPending,
            status: status,
            sinceLastPoll: sinceLastPoll);

    test('a minute without a reachable server becomes an error', () {
      var waited = Duration.zero;
      for (var i = 0; i < 59; i++) {
        waited = poll(waited);
      }
      expect(raatikUnreachableError(waited), isNull);
      waited = poll(waited);
      expect(raatikUnreachableError(waited), isNotNull);
      // Clears by itself, with or without network.
      expect(
          raatikUnreachableError(poll(waited, status: SvcStatus.ready)), isNull);
      expect(raatikUnreachableError(poll(waited, status: SvcStatus.connecting)),
          isNull);
    });

    test('only a running service with an unreachable server counts', () {
      const almost = Duration(seconds: 59);
      expect(poll(almost, status: SvcStatus.connecting), Duration.zero);
      expect(poll(almost, running: false), Duration.zero);
      expect(poll(almost, stopped: true), Duration.zero);
      expect(poll(almost, startPending: true), Duration.zero);
    });

    test('sleep or a hidden page does not count as waiting', () {
      expect(
          raatikUnreachableError(
              poll(second, sinceLastPoll: const Duration(hours: 8))),
          isNull);
    });
  });

  test('identifier is hidden while blocked', () {
    expect(raatikGatedIdentifier('123 456 789', blocked: true), '—');
    expect(raatikGatedIdentifier('123 456 789', blocked: false), '123 456 789');
  });

  group('RaatikServiceGate', () {
    testWidgets('stopped shows Persian title and start label',
        (WidgetTester tester) async {
      await tester.pumpWidget(
        _wrap(
          RaatikServiceGate(
            phase: RaatikServicePhase.stopped,
            copy: _faCopy,
            onStart: () {},
          ),
        ),
      );

      expect(find.text('سرویس اجرا نشده'), findsOneWidget);
      expect(find.text('اجرای سرویس'), findsOneWidget);
      // No body: a stopped service is not a network problem.
      expect(find.byType(Text), findsNWidgets(2));
    });

    testWidgets('starting disables button and shows progress',
        (WidgetTester tester) async {
      var tapped = 0;
      await tester.pumpWidget(
        _wrap(
          RaatikServiceGate(
            phase: RaatikServicePhase.starting,
            copy: _faCopy,
            onStart: () => tapped++,
          ),
        ),
      );

      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      expect(find.text('...در حال برقراری ارتباط با سرور'), findsNWidgets(2));

      expect(find.text('سرویس اجرا نشده'), findsNothing);

      final button = tester.widget<ElevatedButton>(find.byType(ElevatedButton));
      expect(button.onPressed, isNull);

      await tester.tap(find.byType(ElevatedButton));
      await tester.pump();
      expect(tapped, 0);
    });

    testWidgets('connecting shows starting label as title, not stopped title',
        (WidgetTester tester) async {
      await tester.pumpWidget(
        _wrap(
          RaatikServiceGate(
            phase: RaatikServicePhase.connecting,
            copy: _faCopy,
            onStart: () {},
          ),
        ),
      );

      expect(find.text('...در حال برقراری ارتباط با سرور'), findsNWidgets(2));
      expect(find.text('سرویس اجرا نشده'), findsNothing);
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
    });

    testWidgets('ready shows compact success row', (WidgetTester tester) async {
      await tester.pumpWidget(
        _wrap(
          RaatikServiceGate(
            phase: RaatikServicePhase.ready,
            copy: _faCopy,
            onStart: () {},
          ),
        ),
      );

      expect(find.text('آماده به کار'), findsOneWidget);
      expect(find.byType(ElevatedButton), findsNothing);
      expect(find.byType(CircularProgressIndicator), findsNothing);
    });

    testWidgets('failed shows retry action', (WidgetTester tester) async {
      var retried = false;
      await tester.pumpWidget(
        _wrap(
          RaatikServiceGate(
            phase: RaatikServicePhase.failed,
            copy: _faCopy,
            onStart: () => retried = true,
          ),
        ),
      );

      expect(find.text('ناموفق'), findsOneWidget);
      expect(find.text('تلاش مجدد'), findsOneWidget);

      await tester.tap(find.text('تلاش مجدد'));
      await tester.pump();
      expect(retried, isTrue);
    });

    testWidgets('uses live-region semantics container',
        (WidgetTester tester) async {
      await tester.pumpWidget(
        _wrap(
          RaatikServiceGate(
            phase: RaatikServicePhase.stopped,
            copy: _faCopy,
            onStart: () {},
          ),
        ),
      );

      expect(
        find.byWidgetPredicate(
          (widget) =>
              widget is Semantics && widget.properties.liveRegion == true,
        ),
        findsOneWidget,
      );
    });
  });
}
