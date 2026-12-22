import '../../models/platform_model.dart';
import 'update_controller.dart';

class _FfiUpdateBackend implements RaatikUpdateBackend {
  @override
  Future<String> check(bool force) => bind.raatikUpdateCheck(force: force);

  @override
  Future<String> download(String version) =>
      bind.raatikUpdateDownload(version: version);

  @override
  String state() => bind.raatikUpdateState();

  @override
  Future<void> cancel() => bind.raatikUpdateCancel();

  @override
  Future<void> apply(String token) => bind.raatikUpdateApply(token: token);
}

/// The one of the main window, shared by the home and About pages; it lives as
/// long as the program.
final raatikUpdates = RaatikUpdateController(_FfiUpdateBackend());
