import 'dart:math';

/// Seconds to wait before the automatic reconnect that follows a wait of [seconds].
/// Capped so that a session comes back soon after a long outage ends.
int nextReconnectDelay(int seconds) => min(seconds * 2, 32);
