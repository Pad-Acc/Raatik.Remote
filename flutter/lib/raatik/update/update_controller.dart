import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

/// The update functions of the backend. Errors carry the wire code.
abstract class RaatikUpdateBackend {
  Future<String> check(bool force);
  Future<String> download(String version);
  String state();
  Future<void> cancel();
  Future<void> apply(String token);
}

/// UP-C03.
enum UpdatePhase {
  idle,
  checking,
  current,
  available,
  downloading,
  ready,
  blocked,
  applying,
  error,
}

/// UP-C04.
const kRaatikUpdateErrorCodes = <String>[
  'network',
  'tls',
  'invalid_metadata',
  'not_newer',
  'download_failed',
  'hash_mismatch',
  'busy',
  'active_connections',
  'state_unknown',
  'invalid_token',
  'uac_denied',
  'install_failed',
  'rollback_failed',
  'unsupported_installation',
];

/// Not a wire code: `download` answered `busy`, so another window is downloading.
const kRaatikUpdateOtherWindow = 'busy_other_window';

final _codePattern = RegExp('\\b(${kRaatikUpdateErrorCodes.join('|')})\\b');

@immutable
class UpdateSnapshot {
  const UpdateSnapshot({
    this.phase = UpdatePhase.idle,
    this.version,
    this.sizeBytes = 0,
    this.receivedBytes = 0,
    this.installToken,
    this.errorCode,
    this.msi = false,
  });

  factory UpdateSnapshot.parse(String json) {
    final map = jsonDecode(json) as Map<String, dynamic>;
    final metadata = map['metadata'] as Map<String, dynamic>?;
    return UpdateSnapshot(
      phase: UpdatePhase.values.byName(map['state'] as String),
      version: metadata?['version'] as String?,
      sizeBytes: metadata?['sizeBytes'] as int? ?? 0,
      receivedBytes: map['receivedBytes'] as int? ?? 0,
      installToken: map['installToken'] as String?,
      errorCode: map['errorCode'] as String?,
      msi: map['installationKind'] == 'msi',
    );
  }

  final UpdatePhase phase;

  /// The newer version, when one is known.
  final String? version;
  final int sizeBytes;
  final int receivedBytes;
  final String? installToken;
  final String? errorCode;
  final bool msi;

  /// This installation cannot update itself.
  bool get unsupported => msi || errorCode == 'unsupported_installation';

  UpdateSnapshot copyWith({String? errorCode}) => UpdateSnapshot(
        phase: phase,
        version: version,
        sizeBytes: sizeBytes,
        receivedBytes: receivedBytes,
        installToken: installToken,
        errorCode: errorCode ?? this.errorCode,
        msi: msi,
      );

  @override
  bool operator ==(Object other) =>
      other is UpdateSnapshot &&
      other.phase == phase &&
      other.version == version &&
      other.sizeBytes == sizeBytes &&
      other.receivedBytes == receivedBytes &&
      other.installToken == installToken &&
      other.errorCode == errorCode &&
      other.msi == msi;

  @override
  int get hashCode => Object.hash(phase, version, sizeBytes, receivedBytes,
      installToken, errorCode, msi);
}

/// Follows the backend's update state and forwards the user's actions. Nothing
/// here starts a download or an installation by itself.
class RaatikUpdateController {
  RaatikUpdateController(this.backend) {
    _refresh();
  }

  static const startupDelay = Duration(seconds: 30);
  static const downloadPoll = Duration(milliseconds: 250);
  static const statePoll = Duration(milliseconds: 1000);

  final RaatikUpdateBackend backend;
  final _state = ValueNotifier(const UpdateSnapshot());

  ValueListenable<UpdateSnapshot> get state => _state;

  Timer? _startup;
  Timer? _poll;
  Duration? _pollEvery;
  var _watchers = 0;
  var _acting = false;
  var _disposed = false;

  /// The one check after the program started; the backend limits it to one in
  /// 24 hours. Later calls do nothing.
  void scheduleStartupCheck() {
    if (_disposed || _startup != null) return;
    _startup = Timer(startupDelay, () {
      // The reason why the last update was rolled back stays on the screen.
      const keep = {'install_failed', 'rollback_failed'};
      if (!keep.contains(_state.value.errorCode)) unawaited(check());
    });
  }

  /// The state is polled only while somebody watches. Call the result to stop.
  VoidCallback watch() {
    _watchers++;
    // Not at once: the caller may be in the middle of a build.
    scheduleMicrotask(_refresh);
    var released = false;
    return () {
      if (released) return;
      released = true;
      _watchers--;
      _schedulePoll();
    };
  }

  Future<void> check({bool force = false}) async {
    if (_disposed) return;
    final shown = _state.value;
    // Without the error of the last attempt; the answer brings its own.
    _state.value = UpdateSnapshot(
      phase: UpdatePhase.checking,
      version: shown.version,
      sizeBytes: shown.sizeBytes,
      receivedBytes: shown.receivedBytes,
      installToken: shown.installToken,
      msi: shown.msi,
    );
    try {
      await backend.check(force);
      _refresh();
    } catch (error) {
      final code = _codeOf(error, 'network');
      // `busy`: something else is running, and the state shows it.
      _refresh(failure: code == 'busy' ? null : code);
    }
  }

  Future<void> download() {
    final version = _state.value.version;
    if (version == null) return Future.value();
    return _act(() => backend.download(version), 'download_failed');
  }

  Future<void> cancel() => _act(backend.cancel, 'busy');

  Future<void> apply() {
    final token = _state.value.installToken;
    if (token == null || _state.value.phase != UpdatePhase.ready) {
      return Future.value();
    }
    return _act(() => backend.apply(token), 'invalid_token');
  }

  /// One action at a time, so a double click does not ask twice.
  Future<void> _act(Future<Object?> Function() action, String fallback) async {
    if (_disposed || _acting) return;
    _acting = true;
    try {
      await action();
      _refresh();
    } catch (error) {
      var code = _codeOf(error, fallback);
      if (code == 'busy' && fallback == 'download_failed') {
        code = kRaatikUpdateOtherWindow;
      }
      _refresh(failure: code);
    } finally {
      _acting = false;
    }
  }

  static String _codeOf(Object error, String fallback) =>
      _codePattern.firstMatch('$error')?.group(1) ?? fallback;

  /// [failure] is shown when the state itself carries no reason.
  void _refresh({String? failure}) {
    if (_disposed) return;
    try {
      var next = UpdateSnapshot.parse(backend.state());
      final shown = _state.value;
      // A reason that only the caller was told stays while nothing changes.
      failure ??= shown.errorCode == kRaatikUpdateOtherWindow &&
              next.phase == shown.phase
          ? shown.errorCode
          : null;
      if (next.errorCode == null) next = next.copyWith(errorCode: failure);
      _state.value = next;
    } catch (error) {
      debugPrint('update state: $error');
    }
    _schedulePoll();
  }

  void _schedulePoll() {
    final every = _disposed || _watchers == 0
        ? null
        : switch (_state.value.phase) {
            UpdatePhase.downloading => downloadPoll,
            UpdatePhase.blocked || UpdatePhase.applying => statePoll,
            _ => null,
          };
    if (every == _pollEvery) return;
    _poll?.cancel();
    _pollEvery = every;
    _poll = every == null ? null : Timer.periodic(every, (_) => _refresh());
  }

  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _startup?.cancel();
    _poll?.cancel();
    _state.dispose();
  }
}
