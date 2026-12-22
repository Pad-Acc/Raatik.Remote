import 'package:flutter_hbb/raatik/session/reconnect_backoff.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('the wait doubles up to 32 seconds and stays there', () {
    final waits = [1];
    while (waits.length < 8) {
      waits.add(nextReconnectDelay(waits.last));
    }
    expect(waits, [1, 2, 4, 8, 16, 32, 32, 32]);
  });
}
