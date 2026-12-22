import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../text/identifier_widgets.dart';
import '../theme/tokens.dart';

/// Product version a customer reads aloud to the supporter.
class RaatikVersionBadge extends StatelessWidget {
  const RaatikVersionBadge({
    super.key,
    required this.version,
    required this.label,
    required this.copyTooltip,
    this.onCopied,
  });

  final String version;
  final String label;
  final String copyTooltip;
  final VoidCallback? onCopied;

  @override
  Widget build(BuildContext context) {
    final style =
        (Theme.of(context).textTheme.titleMedium ?? const TextStyle()).copyWith(
      fontSize: 18,
      fontWeight: FontWeight.bold,
      height: 1.6,
    );
    return Row(
      key: const ValueKey('raatik-home-version'),
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(label, style: style),
        const SizedBox(width: RaatikTokens.space2),
        RaatikIdentifierText(version, group: false, style: style),
        const SizedBox(width: RaatikTokens.space1),
        IconButton(
          key: const ValueKey('raatik-home-version-copy'),
          tooltip: copyTooltip,
          constraints: const BoxConstraints(
            minWidth: RaatikTokens.minTarget,
            minHeight: RaatikTokens.minTarget,
          ),
          onPressed: () {
            Clipboard.setData(ClipboardData(text: version));
            onCopied?.call();
          },
          icon: const Icon(Icons.copy_rounded, size: 20),
        ),
      ],
    );
  }
}
