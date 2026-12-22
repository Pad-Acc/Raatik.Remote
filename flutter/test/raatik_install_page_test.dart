import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

/// RaatikDesk runs only when installed: the install page must not offer a way
/// around that.
void main() {
  test('install page has no run-without-install action', () {
    final page = File('lib/desktop/pages/install_page.dart');
    expect(page.existsSync(), isTrue, reason: 'run from flutter/ directory');
    expect(page.readAsStringSync().contains('installRunWithoutInstall'), isFalse);
  });
}
