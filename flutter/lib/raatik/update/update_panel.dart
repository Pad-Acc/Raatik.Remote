import 'package:flutter/material.dart';

import '../navigation/app_shell.dart';
import '../text/identifier_widgets.dart';
import '../theme/text_styles.dart';
import '../theme/tokens.dart';
import 'update_controller.dart';

/// English keys of the texts for the UP-C04 codes; Persian is in fa.rs.
const _errorTexts = <String, String>{
  'network': 'Could not connect to the update server.',
  'tls': 'The update server could not be verified.',
  'invalid_metadata': 'The information about the new version is not valid.',
  'not_newer': 'There is no newer version.',
  'download_failed': 'The update was not downloaded completely.',
  'hash_mismatch':
      'The update file could not be verified. Please download it again.',
  'busy': 'An update is already in progress.',
  kRaatikUpdateOtherWindow:
      'The update is already in progress in another window.',
  'active_connections': 'To install, first end the active connections.',
  'state_unknown':
      'The state of the connections is unknown. Nothing was installed.',
  'invalid_token': 'The file is not ready to install. Please check again.',
  'uac_denied':
      'Installation was not allowed. You can keep using this version.',
  'install_failed':
      'Installation failed. The previous version has been restored.',
  'rollback_failed':
      'The previous version could not be fully restored. Do not close the program and contact support.',
  'unsupported_installation':
      'This kind of installation has to be updated with the setup file.',
};

/// The update message of the home page, and with [about] the version and the
/// manual check of the About page. On the home page it takes no room unless
/// there is something to say.
class RaatikUpdatePanel extends StatefulWidget {
  const RaatikUpdatePanel({
    super.key,
    required this.controller,
    required this.tr,
    required this.currentVersion,
    this.about = false,
  });

  final RaatikUpdateController controller;
  final String Function(String) tr;
  final String currentVersion;
  final bool about;

  @override
  State<RaatikUpdatePanel> createState() => _RaatikUpdatePanelState();
}

class _RaatikUpdatePanelState extends State<RaatikUpdatePanel> {
  VoidCallback? _unwatch;

  String Function(String) get tr => widget.tr;
  RaatikUpdateController get controller => widget.controller;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (RaatikPageVisibility.of(context)) {
      _unwatch ??= controller.watch();
    } else {
      _unwatch?.call();
      _unwatch = null;
    }
  }

  @override
  void dispose() {
    _unwatch?.call();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<UpdateSnapshot>(
        valueListenable: controller.state,
        builder: (context, state, _) =>
            widget.about ? _about(context, state) : _home(context, state),
      );

  Widget _home(BuildContext context, UpdateSnapshot state) {
    final rolledBack = state.errorCode == 'install_failed' ||
        state.errorCode == 'rollback_failed';
    final newer = state.version != null &&
        state.phase != UpdatePhase.checking &&
        state.phase != UpdatePhase.current;
    if (!newer && !rolledBack) return const SizedBox.shrink();
    final theme = Theme.of(context);
    return Padding(
      padding: const EdgeInsetsDirectional.only(bottom: RaatikTokens.space4),
      child: Semantics(
        container: true,
        liveRegion: true,
        child: Container(
          key: const ValueKey('raatik-update-banner'),
          padding: const EdgeInsetsDirectional.all(RaatikTokens.space4),
          decoration: BoxDecoration(
            color: theme.colorScheme.primary.withOpacity(.06),
            borderRadius: BorderRadius.circular(RaatikTokens.radiusLg),
            border: Border.all(color: theme.colorScheme.primary),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: _body(context, state),
          ),
        ),
      ),
    );
  }

  Widget _about(BuildContext context, UpdateSnapshot state) {
    final busy = state.phase == UpdatePhase.downloading ||
        state.phase == UpdatePhase.applying;
    final checking = state.phase == UpdatePhase.checking;
    final failedCheck =
        state.phase == UpdatePhase.error && state.version == null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _versionRow(context, tr('Current version'), widget.currentVersion),
        const SizedBox(height: RaatikTokens.space2),
        ..._body(context, state),
        if (checking) _line(context, tr('Checking for a new version...')),
        if (state.phase == UpdatePhase.current)
          _line(context, tr('You already have the latest version.')),
        if (!busy &&
            !state.unsupported &&
            state.errorCode != 'rollback_failed') ...[
          const SizedBox(height: RaatikTokens.space2),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: OutlinedButton.icon(
              style: _buttonStyle,
              onPressed:
                  checking ? null : () => controller.check(force: true),
              icon: const Icon(Icons.refresh_rounded, size: 20),
              label: Text(tr(failedCheck ? 'Retry' : 'Check for updates')),
            ),
          ),
        ],
      ],
    );
  }

  /// What both places show about a newer version or a failure.
  List<Widget> _body(BuildContext context, UpdateSnapshot state) {
    final error = state.errorCode;
    if (state.unsupported) {
      return [
        if (state.version != null) ..._title(context, state),
        if (state.version != null || widget.about)
          _line(context, tr(_errorTexts['unsupported_installation']!)),
      ];
    }
    final errorLine = error == null
        ? null
        : _line(context, tr(_errorTexts[error] ?? error),
            color: Theme.of(context).colorScheme.error);
    final version = state.version;
    if (version == null ||
        state.phase == UpdatePhase.checking ||
        state.phase == UpdatePhase.current) {
      return [if (errorLine != null) errorLine];
    }
    final button = switch (state.phase) {
      UpdatePhase.available =>
        _primary(Icons.download_rounded, 'Update', controller.download),
      UpdatePhase.downloading => OutlinedButton.icon(
          style: _buttonStyle,
          onPressed: controller.cancel,
          icon: const Icon(Icons.close_rounded, size: 20),
          label: Text(tr('Cancel')),
        ),
      UpdatePhase.ready => _primary(
          Icons.restart_alt_rounded, 'Install and restart', controller.apply),
      // The reason is in the line above; a new click is needed afterwards.
      UpdatePhase.blocked =>
        _primary(Icons.restart_alt_rounded, 'Install and restart', null),
      UpdatePhase.error
          when error != 'rollback_failed' && error != 'not_newer' =>
        _primary(Icons.refresh_rounded, 'Retry', controller.download),
      _ => null,
    };
    return [
      ..._title(context, state),
      if (state.phase == UpdatePhase.downloading) ..._progress(context, state),
      if (state.phase == UpdatePhase.ready ||
          state.phase == UpdatePhase.blocked)
        _line(context, tr('Ready to install')),
      if (state.phase == UpdatePhase.applying) ...[
        _line(context,
            tr('Installing. The program will close and open again by itself.')),
        const SizedBox(height: RaatikTokens.space2),
        const LinearProgressIndicator(),
      ],
      if (errorLine != null) errorLine,
      if (button != null) ...[
        const SizedBox(height: RaatikTokens.space3),
        Align(alignment: AlignmentDirectional.centerEnd, child: button),
      ],
    ];
  }

  List<Widget> _title(BuildContext context, UpdateSnapshot state) => [
        Text(tr('A new version is available'),
            style: RaatikTextStyles.titleMd(context)),
        const SizedBox(height: RaatikTokens.space1),
        _versionRow(context, tr('New version'), state.version!),
      ];

  List<Widget> _progress(BuildContext context, UpdateSnapshot state) {
    final done = state.sizeBytes > 0
        ? (state.receivedBytes / state.sizeBytes).clamp(0.0, 1.0)
        : 0.0;
    return [
      _line(context, tr('Downloading update')),
      const SizedBox(height: RaatikTokens.space2),
      Row(
        children: [
          Expanded(child: LinearProgressIndicator(value: done)),
          const SizedBox(width: RaatikTokens.space2),
          RaatikIdentifierText('${(done * 100).floor()}%', group: false),
        ],
      ),
    ];
  }

  Widget _versionRow(BuildContext context, String label, String version) =>
      Wrap(
        spacing: RaatikTokens.space2,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Text(label, style: RaatikTextStyles.body(context)),
          RaatikIdentifierText(version, group: false),
        ],
      );

  Widget _line(BuildContext context, String text, {Color? color}) => Padding(
        padding: const EdgeInsetsDirectional.only(top: RaatikTokens.space1),
        child: Text(text,
            style: RaatikTextStyles.body(context).copyWith(color: color)),
      );

  Widget _primary(IconData icon, String key, VoidCallback? onPressed) =>
      FilledButton.icon(
        style: _buttonStyle,
        onPressed: onPressed,
        icon: Icon(icon, size: 20),
        label: Text(tr(key)),
      );
}

const _buttonStyle = ButtonStyle(
  minimumSize: MaterialStatePropertyAll(Size(120, RaatikTokens.minTarget)),
);
