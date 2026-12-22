import 'dart:async';
import 'dart:io';
import 'dart:convert';

import 'package:auto_size_text/auto_size_text.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_hbb/common.dart';
import 'package:flutter_hbb/common/formatter/id_formatter.dart';
import 'package:flutter_hbb/common/widgets/animated_rotation_widget.dart';
import 'package:flutter_hbb/common/widgets/custom_password.dart';
import 'package:flutter_hbb/consts.dart';
import 'package:flutter_hbb/desktop/pages/connection_page.dart';
import 'package:flutter_hbb/desktop/pages/desktop_setting_page.dart';
import 'package:flutter_hbb/desktop/pages/desktop_tab_page.dart';
import 'package:flutter_hbb/desktop/widgets/update_progress.dart';
import 'package:flutter_hbb/models/platform_model.dart';
import 'package:flutter_hbb/models/server_model.dart';
import 'package:flutter_hbb/models/state_model.dart';
import 'package:flutter_hbb/common/widgets/peer_tab_page.dart';
import 'package:flutter_hbb/raatik/home/home_layout.dart';
import 'package:flutter_hbb/raatik/navigation/app_shell.dart';
import 'package:flutter_hbb/raatik/home/service_gate.dart';
import 'package:flutter_hbb/raatik/text/identifier_widgets.dart';
import 'package:flutter_hbb/raatik/update/update_ffi_backend.dart';
import 'package:flutter_hbb/raatik/update/update_panel.dart';
import 'package:flutter_hbb/raatik/theme/text_styles.dart';
import 'package:flutter_hbb/raatik/theme/tokens.dart';
import 'package:flutter_hbb/utils/multi_window_manager.dart';
import 'package:flutter_hbb/utils/platform_channel.dart';
import 'package:get/get.dart';
import 'package:provider/provider.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:window_manager/window_manager.dart';
import 'package:window_size/window_size.dart' as window_size;
import '../widgets/button.dart';

class DesktopHomePage extends StatefulWidget {
  const DesktopHomePage({Key? key}) : super(key: key);

  @override
  State<DesktopHomePage> createState() => _DesktopHomePageState();
}

const borderColor = Color(0xFF2F65BA);

class _DesktopHomePageState extends State<DesktopHomePage>
    with AutomaticKeepAliveClientMixin, WidgetsBindingObserver {
  @override
  bool get wantKeepAlive => true;
  var systemError = '';
  String? _version;
  StreamSubscription? _uniLinksSubscription;
  var svcStopped = false.obs;
  final _osServiceRunning = true.obs;
  bool _osServiceStarting = false;
  final _osServiceComingUp = true.obs;
  final _unreachableError = RxnString();
  final _sinceOpen = Stopwatch()..start();
  final _sinceLastPoll = Stopwatch()..start();
  Duration _unreachableFor = Duration.zero;
  final _hiddenIdentifier = TextEditingController(
      text: raatikGatedIdentifier('', blocked: true));
  var watchIsCanScreenRecording = false;
  var watchIsProcessTrust = false;
  var watchIsInputMonitoring = false;
  var watchIsCanRecordAudio = false;
  Timer? _updateTimer;
  Timer? _serviceStartTimeout;
  bool _serviceStartPending = false;
  bool _pageVisible = true;
  DateTime? _serviceStartDeadline;
  Duration? _serviceStartRemaining;
  Completer<void>? _serviceStartResume;
  Completer<void>? _servicePollGate;
  String? _serviceStartError;
  bool isCardClosed = false;

  static const _serviceStartTimeoutDuration = Duration(seconds: 12);

  final RxBool _editHover = false.obs;
  final RxBool _block = false.obs;

  final GlobalKey _childKey = GlobalKey();

  @override
  Widget build(BuildContext context) {
    super.build(context);
    final isIncomingOnly = bind.isIncomingOnly();
    final isOutgoingOnly = bind.isOutgoingOnly();
    final showReceive = !isOutgoingOnly;
    final showConnect = !isIncomingOnly;
    final shell = RaatikShellScope.maybeOf(context);
    final onOpenHistory = shell != null && shell.historyEnabled
        ? () => shell.destination.value = RaatikDestination.history
        : null;
    final connectPanel = showConnect
        ? buildConnectToPeerPanel(context)
        : const SizedBox.shrink();
    final recent =
        showConnect ? const PeerTabPage(scrollsWithParent: true) : null;

    Widget homeLayout({
      required Widget serviceGate,
      required bool blocked,
    }) =>
        _buildBlock(
          child: RaatikHomeLayout(
            serviceGate: serviceGate,
            receivePanel: showReceive
                ? buildReceiveSupportPanel(context, blocked: blocked)
                : const SizedBox.shrink(),
            connectPanel: connectPanel,
            showConnectPanel: showConnect,
            showReceivePanel: showReceive,
            blocked: blocked,
            recent: recent,
            onOpenHistory: onOpenHistory,
            version: _version,
            onVersionCopied: () => showToast(translate("Copied")),
            updateBanner: isWindows
                ? RaatikUpdatePanel(
                    controller: raatikUpdates,
                    tr: translate,
                    currentVersion: _version ?? '',
                  )
                : null,
          ),
        );

    if (isOutgoingOnly) {
      return homeLayout(
        serviceGate: const SizedBox.shrink(),
        blocked: false,
      );
    }

    return Obx(() {
      final phase = deriveRaatikServicePhase(
        stopped: svcStopped.value,
        osServiceRunning: _osServiceRunning.value,
        osServiceComingUp: _osServiceComingUp.value,
        status: stateGlobal.svcStatus.value,
        startPending: _serviceStartPending,
        error: _serviceStartError ?? _unreachableError.value,
      );
      final blocked = phase != RaatikServicePhase.ready;
      final copy = RaatikServiceGateCopy(
        stoppedTitle: translate('Service is not running'),
        startLabel: translate('Start service'),
        startingLabel: translate('connecting_status'),
        readyLabel: translate('Ready'),
        failedTitle: translate('Failed'),
        retryBody: translate('Retry'),
      );

      return homeLayout(
        serviceGate: RaatikServiceGate(
          phase: phase,
          copy: copy,
          onStart: _serviceStartPending ? null : _handleServiceStart,
        ),
        blocked: blocked,
      );
    });
  }

  Widget _buildBlock({required Widget child}) {
    return buildRemoteBlock(
        block: _block, mask: true, use: canBeBlocked, child: child);
  }

  Future<void> _pollConnectStatus() async {
    final status =
        jsonDecode(await bind.mainGetConnectStatus()) as Map<String, dynamic>;
    final statusNum = status['status_num'] as int;
    if (statusNum == 0) {
      stateGlobal.svcStatus.value = SvcStatus.connecting;
    } else if (statusNum == -1) {
      stateGlobal.svcStatus.value = SvcStatus.notReady;
    } else if (statusNum == 1) {
      stateGlobal.svcStatus.value = SvcStatus.ready;
    } else {
      stateGlobal.svcStatus.value = SvcStatus.notReady;
    }
    try {
      stateGlobal.videoConnCount.value = status['video_conn_count'] as int;
    } catch (_) {}
  }

  bool _pollOsService() {
    // Asked first: a service that comes up in between must not look stopped.
    _osServiceStarting = bind.mainIsOsServiceStarting();
    _osServiceComingUp.value = raatikServiceComingUp(
        starting: _osServiceStarting, sinceOpen: _sinceOpen.elapsed);
    return _osServiceRunning.value = bind.mainIsOsServiceRunning();
  }

  void _trackUnreachableServer() {
    _unreachableFor = raatikUnreachableFor(_unreachableFor,
        stopped: svcStopped.value,
        osServiceRunning: _osServiceRunning.value,
        startPending: _serviceStartPending,
        status: stateGlobal.svcStatus.value,
        sinceLastPoll: _sinceLastPoll.elapsed);
    _sinceLastPoll.reset();
    _unreachableError.value = raatikUnreachableError(_unreachableFor);
  }

  Future<void> _handleServiceStart() async {
    if (_serviceStartPending) return;
    setState(() {
      _serviceStartPending = true;
      _serviceStartError = null;
      _unreachableFor = Duration.zero;
      _unreachableError.value = null;
    });
    _armServiceStartTimeout(_serviceStartTimeoutDuration);
    try {
      if (_pollOsService()) {
        await start_service(true);
      } else if (!_osServiceStarting) {
        await bind.mainRepairOsService();
      }
      await _waitUntilServiceReady();
    } catch (e, st) {
      debugPrint('[RaatikServiceGate] Service start failed: $e\n$st');
      if (mounted) {
        setState(() {
          _serviceStartPending = false;
          _serviceStartError = e.toString();
        });
      }
    }
  }

  void _armServiceStartTimeout(Duration duration) {
    _serviceStartTimeout?.cancel();
    final remaining = duration.isNegative ? Duration.zero : duration;
    _serviceStartRemaining = remaining;
    _serviceStartDeadline = DateTime.now().add(remaining);
    if (!_pageVisible) return;
    if (remaining == Duration.zero) {
      _failServiceStartTimeout();
      return;
    }
    _serviceStartTimeout = Timer(remaining, _failServiceStartTimeout);
  }

  void _failServiceStartTimeout() {
    _serviceStartTimeout = null;
    if (!mounted || !_serviceStartPending) return;
    debugPrint('[RaatikServiceGate] Service start timed out after 12s');
    setState(() {
      _serviceStartPending = false;
      _serviceStartError = 'timeout';
    });
  }

  void _pauseServiceStartTimers() {
    if (!_serviceStartPending) return;
    final deadline = _serviceStartDeadline;
    if (deadline != null) {
      final left = deadline.difference(DateTime.now());
      _serviceStartRemaining = left.isNegative ? Duration.zero : left;
    }
    _serviceStartTimeout?.cancel();
    _serviceStartTimeout = null;
    _interruptServiceStartPoll();
  }

  void _resumeServiceStartTimers() {
    if (_serviceStartPending) {
      final remaining = _serviceStartRemaining ?? Duration.zero;
      if (remaining <= Duration.zero) {
        _failServiceStartTimeout();
      } else {
        _armServiceStartTimeout(remaining);
      }
    }
    _signalServiceStartResume();
  }

  void _interruptServiceStartPoll() {
    final gate = _servicePollGate;
    if (gate != null && !gate.isCompleted) gate.complete();
  }

  void _signalServiceStartResume() {
    final resume = _serviceStartResume;
    _serviceStartResume = null;
    if (resume != null && !resume.isCompleted) resume.complete();
  }

  Future<void> _waitForServiceStartResume() {
    if (_pageVisible) return Future<void>.value();
    final resume = _serviceStartResume ??= Completer<void>();
    return resume.future;
  }

  Future<void> _delayServiceStartPoll() async {
    final gate = Completer<void>();
    _servicePollGate = gate;
    final timer = Timer(const Duration(milliseconds: 500), () {
      if (!gate.isCompleted) gate.complete();
    });
    try {
      await gate.future;
    } finally {
      timer.cancel();
      if (identical(_servicePollGate, gate)) _servicePollGate = null;
    }
  }

  Future<void> _waitUntilServiceReady() async {
    while (mounted && _serviceStartPending) {
      if (!_pageVisible) {
        await _waitForServiceStartResume();
        continue;
      }
      await _pollConnectStatus();
      if (!mounted || !_serviceStartPending || !_pageVisible) continue;
      final stopped = await mainGetBoolOption(kOptionStopService);
      if (!mounted || !_serviceStartPending || !_pageVisible) continue;
      if (stopped != svcStopped.value) {
        svcStopped.value = stopped;
      }
      if (_pollOsService() &&
          !stopped &&
          stateGlobal.svcStatus.value == SvcStatus.ready) {
        _serviceStartTimeout?.cancel();
        _serviceStartTimeout = null;
        if (!mounted) return;
        setState(() {
          _serviceStartPending = false;
          _serviceStartError = null;
        });
        return;
      }
      await _delayServiceStartPoll();
    }
  }

  /// Dominant receive panel (customer path): logo, ID, one-time password, copy CTA.
  Widget buildReceiveSupportPanel(BuildContext context,
      {required bool blocked}) {
    final isIncomingOnly = bind.isIncomingOnly();
    final isOutgoingOnly = bind.isOutgoingOnly();
    final children = <Widget>[
      if (!isOutgoingOnly) buildPresetPasswordWarning(),
      if (bind.isCustomClient())
        Align(
          alignment: Alignment.center,
          child: loadPowered(context),
        ),
      Align(
        alignment: Alignment.center,
        child: loadLogo(),
      ),
      buildTip(context),
      if (!isOutgoingOnly) buildIDBoard(context, blocked: blocked),
      if (!isOutgoingOnly) buildPasswordBoard(context, blocked: blocked),
      if (!isOutgoingOnly) buildCopyIdPasswordCta(context, blocked: blocked),
      FutureBuilder<Widget>(
        future: Future.value(
            Obx(() => buildHelpCards(stateGlobal.updateUrl.value))),
        builder: (_, data) {
          if (data.hasData) {
            if (isIncomingOnly) {
              if (isInHomePage()) {
                Future.delayed(Duration(milliseconds: 300), () {
                  _updateWindowSize();
                });
              }
            }
            return data.data!;
          } else {
            return const Offstage();
          }
        },
      ),
    ];
    final textColor = Theme.of(context).textTheme.titleLarge?.color;
    final panelBorder = Theme.of(context).dividerColor.withOpacity(0.45);
    return ChangeNotifierProvider.value(
      value: gFFI.serverModel,
      child: Container(
        decoration: BoxDecoration(
          color: Theme.of(context).colorScheme.background,
          borderRadius: BorderRadius.circular(RaatikTokens.radiusLg),
          border: Border.all(color: panelBorder),
        ),
        child: Stack(
          children: [
            Column(
              key: _childKey,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: children,
            ),
            if (isOutgoingOnly)
              PositionedDirectional(
                bottom: 6,
                start: 12,
                child: Align(
                  alignment: AlignmentDirectional.centerStart,
                  child: InkWell(
                    child: Obx(
                      () => Icon(
                        Icons.settings,
                        color: _editHover.value
                            ? textColor
                            : Colors.grey.withOpacity(0.5),
                        size: 22,
                      ),
                    ),
                    onTap: () => {
                      if (DesktopSettingPage.tabKeys.isNotEmpty)
                        {
                          DesktopSettingPage.switch2page(
                              DesktopSettingPage.tabKeys[0])
                        }
                    },
                    onHover: (value) => _editHover.value = value,
                  ),
                ),
              )
          ],
        ),
      ),
    );
  }

  /// Secondary connect panel (support path): peer ID + connect + recent list.
  Widget buildConnectToPeerPanel(BuildContext context) {
    final panelBorder = Theme.of(context).dividerColor.withOpacity(0.45);
    return Container(
      decoration: BoxDecoration(
        color: Theme.of(context).scaffoldBackgroundColor,
        borderRadius: BorderRadius.circular(RaatikTokens.radiusLg),
        border: Border.all(color: panelBorder),
      ),
      child: const ConnectionPage(
        includeRecentPeers: false,
        showHeading: false,
      ),
    );
  }

  Widget buildCopyIdPasswordCta(BuildContext context,
      {required bool blocked}) {
    final model = gFFI.serverModel;
    return Padding(
      padding: const EdgeInsetsDirectional.fromSTEB(20, 4, 16, 12),
      child: SizedBox(
        height: 44,
        width: double.infinity,
        child: ElevatedButton.icon(
          onPressed: blocked
              ? null
              : () {
                  final id = identifierClipboardText(model.serverId.text);
                  final pwd = identifierClipboardText(model.serverPasswd.text);
                  final text = pwd.isEmpty ? id : '$id\n$pwd';
                  if (text.isEmpty) return;
                  Clipboard.setData(ClipboardData(text: text));
                  showToast(translate("Copied"));
                },
          icon: const Padding(
            padding: EdgeInsetsDirectional.only(end: RaatikTokens.spaceSm),
            child: Icon(Icons.copy_rounded, size: 18),
          ),
          label: Text(translate("Copy ID and password")),
        ),
      ),
    );
  }

  buildIDBoard(BuildContext context, {required bool blocked}) {
    final model = gFFI.serverModel;
    return Container(
      margin: const EdgeInsetsDirectional.only(start: 20, end: 11),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.baseline,
        textBaseline: TextBaseline.alphabetic,
        children: [
          Container(
            width: 2,
            decoration: const BoxDecoration(color: MyTheme.accent),
          ).marginOnly(top: 5),
          Expanded(
            child: Padding(
              padding: const EdgeInsetsDirectional.only(start: 7),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        translate("My ID"),
                        style: TextStyle(
                            fontSize: 14,
                            color: Theme.of(context)
                                .textTheme
                                .titleLarge
                                ?.color
                                ?.withOpacity(0.5)),
                      ).marginOnly(top: 5),
                      buildPopupMenu(context)
                    ],
                  ),
                  GestureDetector(
                    onDoubleTap: () {
                      if (blocked) return;
                      Clipboard.setData(ClipboardData(
                          text: identifierClipboardText(model.serverId.text)));
                      showToast(translate("Copied"));
                    },
                    child: RaatikIdentifierField(
                      controller: blocked ? _hiddenIdentifier : model.serverId,
                      readOnly: true,
                      textAlign: TextAlign.start,
                      style: RaatikTextStyles.displayId(context),
                      decoration: const InputDecoration(
                        border: InputBorder.none,
                        contentPadding: EdgeInsetsDirectional.only(
                            top: RaatikTokens.space2,
                            bottom: RaatikTokens.space2,
                            start: RaatikTokens.space1),
                      ),
                    ),
                  )
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget buildPopupMenu(BuildContext context) {
    final textColor = Theme.of(context).textTheme.titleLarge?.color;
    RxBool hover = false.obs;
    return InkWell(
      onTap: DesktopTabPage.onAddSetting,
      child: Tooltip(
        message: translate('Settings'),
        child: Obx(
          () => CircleAvatar(
            radius: 15,
            backgroundColor: hover.value
                ? Theme.of(context).scaffoldBackgroundColor
                : Theme.of(context).colorScheme.background,
            child: Icon(
              Icons.more_vert_outlined,
              size: 20,
              color: hover.value ? textColor : textColor?.withOpacity(0.5),
            ),
          ),
        ),
      ),
      onHover: (value) => hover.value = value,
    );
  }

  buildPasswordBoard(BuildContext context, {required bool blocked}) {
    return ChangeNotifierProvider.value(
        value: gFFI.serverModel,
        child: Consumer<ServerModel>(
          builder: (context, model, child) {
            return buildPasswordBoard2(context, model, blocked: blocked);
          },
        ));
  }

  buildPasswordBoard2(BuildContext context, ServerModel model,
      {required bool blocked}) {
    RxBool refreshHover = false.obs;
    RxBool editHover = false.obs;
    final textColor = Theme.of(context).textTheme.titleLarge?.color;
    final showOneTime = model.approveMode != 'click' &&
        model.verificationMethod != kUsePermanentPassword;
    return Container(
      margin: const EdgeInsetsDirectional.fromSTEB(20, 13, 16, 13),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.baseline,
        textBaseline: TextBaseline.alphabetic,
        children: [
          Container(
            width: 2,
            decoration: BoxDecoration(color: MyTheme.accent),
          ),
          Expanded(
            child: Padding(
              padding: const EdgeInsetsDirectional.only(start: 7),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  AutoSizeText(
                    translate("One-time Password"),
                    style: TextStyle(
                        fontSize: 14, color: textColor?.withOpacity(0.5)),
                    maxLines: 1,
                  ),
                  Row(
                    children: [
                      Expanded(
                        child: GestureDetector(
                          onDoubleTap: () {
                            if (showOneTime && !blocked) {
                              Clipboard.setData(ClipboardData(
                                  text: identifierClipboardText(
                                      model.serverPasswd.text)));
                              showToast(translate("Copied"));
                            }
                          },
                          child: RaatikIdentifierField(
                            controller: blocked
                                ? _hiddenIdentifier
                                : model.serverPasswd,
                            readOnly: true,
                            textAlign: TextAlign.start,
                            style: RaatikTextStyles.identifier(context,
                                fontSize: 16),
                            decoration: const InputDecoration(
                              border: InputBorder.none,
                              contentPadding: EdgeInsetsDirectional.only(
                                  top: RaatikTokens.space3,
                                  bottom: RaatikTokens.space2,
                                  start: RaatikTokens.space1),
                            ),
                          ),
                        ),
                      ),
                      if (showOneTime)
                        Padding(
                          padding:
                              const EdgeInsetsDirectional.only(end: 8, top: 4),
                          child: AnimatedRotationWidget(
                            onPressed: () => bind.mainUpdateTemporaryPassword(),
                            child: Tooltip(
                              message: translate('Refresh Password'),
                              child: Obx(() => RotatedBox(
                                  quarterTurns: 2,
                                  child: Icon(
                                    Icons.refresh,
                                    color: refreshHover.value
                                        ? textColor
                                        : Color(0xFFDDDDDD),
                                    size: 22,
                                  ))),
                            ),
                            onHover: (value) => refreshHover.value = value,
                          ),
                        ),
                      if (!bind.isDisableSettings())
                        InkWell(
                          child: Tooltip(
                            message: translate('Change Password'),
                            child: Obx(
                              () => Padding(
                                padding: const EdgeInsetsDirectional.only(
                                    end: 8, top: 4),
                                child: Icon(
                                  Icons.edit,
                                  color: editHover.value
                                      ? textColor
                                      : Color(0xFFDDDDDD),
                                  size: 22,
                                ),
                              ),
                            ),
                          ),
                          onTap: () => DesktopSettingPage.switch2page(
                              SettingsTabKey.safety),
                          onHover: (value) => editHover.value = value,
                        ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  buildTip(BuildContext context) {
    final isOutgoingOnly = bind.isOutgoingOnly();
    return Padding(
      padding: const EdgeInsetsDirectional.fromSTEB(20, 16, 16, 5),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.start,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (!isOutgoingOnly)
            Text(
              translate("Your Desktop"),
              textAlign: TextAlign.start,
              style: Theme.of(context).textTheme.titleLarge,
            ),
          SizedBox(
            height: 10.0,
          ),
          if (!isOutgoingOnly)
            Text(
              translate("desk_tip"),
              overflow: TextOverflow.clip,
              style: Theme.of(context).textTheme.bodySmall,
            ),
          if (isOutgoingOnly)
            Text(
              translate("outgoing_only_desk_tip"),
              overflow: TextOverflow.clip,
              style: Theme.of(context).textTheme.bodySmall,
            ),
        ],
      ),
    );
  }

  Widget buildHelpCards(String updateUrl) {
    if (!bind.isCustomClient() &&
        updateUrl.isNotEmpty &&
        !isCardClosed &&
        bind.mainUriPrefixSync().contains('rustdesk')) {
      final isToUpdate = (isWindows || isMacOS) && bind.mainIsInstalled();
      String btnText = isToUpdate ? 'Update' : 'Download';
      GestureTapCallback onPressed = () async {
        final Uri url = Uri.parse('https://rustdesk.com/download');
        await launchUrl(url);
      };
      if (isToUpdate) {
        onPressed = () {
          handleUpdate(updateUrl);
        };
      }
      return buildInstallCard(
          "Status",
          "${translate("new-version-of-{${bind.mainGetAppNameSync()}}-tip")} (${bind.mainGetNewVersion()}).",
          btnText,
          onPressed,
          closeButton: true,
          help: isToUpdate ? 'Changelog' : null,
          link: isToUpdate
              ? 'https://github.com/rustdesk/rustdesk/releases/tag/${bind.mainGetNewVersion()}'
              : null);
    }
    if (systemError.isNotEmpty) {
      return buildInstallCard("", systemError, "", () {});
    }

    if (isWindows && !bind.isDisableInstallation()) {
      if (!bind.mainIsInstalled()) {
        return buildInstallCard(
            "", bind.isOutgoingOnly() ? "" : "install_tip", "Install",
            () async {
          await rustDeskWinManager.closeAllSubWindows();
          bind.mainGotoInstall();
        });
      } else if (bind.mainIsInstalledLowerVersion()) {
        return buildInstallCard(
            "Status", "Your installation is lower version.", "Click to upgrade",
            () async {
          await rustDeskWinManager.closeAllSubWindows();
          bind.mainUpdateMe();
        });
      }
    } else if (isMacOS) {
      final isOutgoingOnly = bind.isOutgoingOnly();
      if (!(isOutgoingOnly || bind.mainIsCanScreenRecording(prompt: false))) {
        return buildInstallCard("Permissions", "config_screen", "Configure",
            () async {
          bind.mainIsCanScreenRecording(prompt: true);
          // macOS shows the request prompt only once per app, so later
          // presses would do nothing without opening the settings pane.
          launchUrl(Uri.parse(
              'x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture'));
          watchIsCanScreenRecording = true;
        }, help: 'Help', link: translate("doc_mac_permission"));
      } else if (!isOutgoingOnly && !bind.mainIsProcessTrusted(prompt: false)) {
        return buildInstallCard("Permissions", "config_acc", "Configure",
            () async {
          bind.mainIsProcessTrusted(prompt: true);
          watchIsProcessTrust = true;
        }, help: 'Help', link: translate("doc_mac_permission"));
      } else if (!bind.mainIsCanInputMonitoring(prompt: false)) {
        return buildInstallCard("Permissions", "config_input", "Configure",
            () async {
          bind.mainIsCanInputMonitoring(prompt: true);
          watchIsInputMonitoring = true;
        }, help: 'Help', link: translate("doc_mac_permission"));
      } else if (!isOutgoingOnly &&
          !svcStopped.value &&
          bind.mainIsInstalled() &&
          !bind.mainIsInstalledDaemon(prompt: false)) {
        return buildInstallCard("", "install_daemon_tip", "Install", () async {
          bind.mainIsInstalledDaemon(prompt: true);
        });
      }
      //// Disable microphone configuration for macOS. We will request the permission when needed.
      // else if ((await osxCanRecordAudio() !=
      //     PermissionAuthorizeType.authorized)) {
      //   return buildInstallCard("Permissions", "config_microphone", "Configure",
      //       () async {
      //     osxRequestAudio();
      //     watchIsCanRecordAudio = true;
      //   });
      // }
    } else if (isLinux) {
      if (bind.isOutgoingOnly()) {
        return Container();
      }
      final LinuxCards = <Widget>[];
      final drmSupported = bind.mainIsInstalled() &&
          bind.mainGetCommonSync(key: 'is-drm-capture-supported') == 'true';
      if (drmSupported && mainGetBoolOptionSync(kOptionAllowDrmCapture)) {
        // DRM capture reaches the session and the login screen: no warning.
      } else if (drmSupported &&
          !isOptionFixed(kOptionAllowDrmCapture) &&
          !bind.isDisableSettings()) {
        final currentIsWayland = bind.mainCurrentIsWayland();
        if (currentIsWayland || bind.mainIsLoginWayland()) {
          LinuxCards.add(buildInstallCard(
              "Warning",
              currentIsWayland ? "wayland-drm-tip" : "login-wayland-drm-tip",
              "Enable", () async {
            await mainSetBoolOption(kOptionAllowDrmCapture, true);
            setState(() {});
          },
              marginTop: LinuxCards.isEmpty ? 20.0 : 5.0,
              help: 'Help',
              link: 'https://raatik.com'));
        }
      } else if (bind.mainCurrentIsWayland()) {
        LinuxCards.add(buildInstallCard(
            "Warning", "wayland_experiment_tip", "", () async {},
            marginTop: LinuxCards.isEmpty ? 20.0 : 5.0,
            help: 'Help',
            link: 'https://raatik.com'));
      } else if (bind.mainIsLoginWayland()) {
        LinuxCards.add(buildInstallCard("Warning",
            "Login screen using Wayland is not supported", "", () async {},
            marginTop: LinuxCards.isEmpty ? 20.0 : 5.0,
            help: 'Help',
            link: 'https://raatik.com'));
      }
      if (LinuxCards.isNotEmpty) {
        return Column(
          children: LinuxCards,
        );
      }
    }
    if (bind.isIncomingOnly()) {
      final quitButtonText =
          bind.mainGetBuildinOption(key: kOptionQuitButtonText).trim();
      return Align(
        alignment: AlignmentDirectional.centerEnd,
        child: OutlinedButton(
          onPressed: () {
            SystemNavigator.pop(); // Close the application
            // https://github.com/flutter/flutter/issues/66631
            if (isWindows) {
              exit(0);
            }
          },
          child: Text(quitButtonText.isEmpty ? translate('Quit') : quitButtonText),
        ),
      ).marginAll(14);
    }
    return Container();
  }

  Widget buildInstallCard(String title, String content, String btnText,
      GestureTapCallback onPressed,
      {double marginTop = 20.0,
      String? help,
      String? link,
      bool? closeButton,
      String? closeOption}) {
    if (bind.mainGetBuildinOption(key: kOptionHideHelpCards) == 'Y' &&
        content != 'install_daemon_tip') {
      return const SizedBox();
    }
    void closeCard() async {
      if (closeOption != null) {
        await bind.mainSetLocalOption(key: closeOption, value: 'N');
        if (bind.mainGetLocalOption(key: closeOption) == 'N') {
          setState(() {
            isCardClosed = true;
          });
        }
      } else {
        setState(() {
          isCardClosed = true;
        });
      }
    }

    return Stack(
      children: [
        Container(
          margin: EdgeInsets.fromLTRB(
              0, marginTop, 0, bind.isIncomingOnly() ? marginTop : 0),
          child: Container(
              decoration: BoxDecoration(
                  gradient: LinearGradient(
                begin: Alignment.centerLeft,
                end: Alignment.centerRight,
                colors: [
                  Color.fromARGB(255, 226, 66, 188),
                  Color.fromARGB(255, 244, 114, 124),
                ],
              )),
              padding: EdgeInsets.all(20),
              child: Column(
                  mainAxisAlignment: MainAxisAlignment.start,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: (title.isNotEmpty
                          ? <Widget>[
                              Center(
                                  child: Text(
                                translate(title),
                                style: TextStyle(
                                    color: Colors.white,
                                    fontWeight: FontWeight.bold,
                                    fontSize: 15),
                              ).marginOnly(bottom: 6)),
                            ]
                          : <Widget>[]) +
                      <Widget>[
                        if (content.isNotEmpty)
                          Text(
                            translate(content),
                            style: TextStyle(
                                height: 1.5,
                                color: Colors.white,
                                fontWeight: FontWeight.normal,
                                fontSize: 13),
                          ).marginOnly(bottom: 20)
                      ] +
                      (btnText.isNotEmpty
                          ? <Widget>[
                              Row(
                                  mainAxisAlignment: MainAxisAlignment.center,
                                  children: [
                                    FixedWidthButton(
                                      width: 150,
                                      padding: 8,
                                      isOutline: true,
                                      text: translate(btnText),
                                      textColor: Colors.white,
                                      borderColor: Colors.white,
                                      textSize: 20,
                                      radius: 10,
                                      onTap: onPressed,
                                    )
                                  ])
                            ]
                          : <Widget>[]) +
                      (help != null
                          ? <Widget>[
                              Center(
                                  child: InkWell(
                                      onTap: () async =>
                                          await launchUrl(Uri.parse(link!)),
                                      child: Text(
                                        translate(help),
                                        style: TextStyle(
                                            decoration:
                                                TextDecoration.underline,
                                            color: Colors.white,
                                            fontSize: 12),
                                      )).marginOnly(top: 6)),
                            ]
                          : <Widget>[]))),
        ),
        if (closeButton != null && closeButton == true)
          PositionedDirectional(
            top: 18,
            end: 0,
            child: IconButton(
              icon: Icon(
                Icons.close,
                color: Colors.white,
                size: 20,
              ),
              onPressed: closeCard,
            ),
          ),
      ],
    );
  }

  void _startPolling() {
    if (_updateTimer != null) return;
    _updateTimer = periodic_immediate(const Duration(seconds: 1), () async {
      await gFFI.serverModel.fetchID();
      final error = await bind.mainGetError();
      if (systemError != error) {
        systemError = error;
        setState(() {});
      }
      final wasRunning = _osServiceRunning.value;
      final running = _pollOsService();
      final v = await mainGetBoolOption(kOptionStopService);
      if (v != svcStopped.value) {
        svcStopped.value = v;
        setState(() {});
      }
      if (watchIsCanScreenRecording) {
        if (bind.mainIsCanScreenRecording(prompt: false)) {
          watchIsCanScreenRecording = false;
          setState(() {});
        }
      }
      if (watchIsProcessTrust) {
        if (bind.mainIsProcessTrusted(prompt: false)) {
          watchIsProcessTrust = false;
          setState(() {});
        }
      }
      if (watchIsInputMonitoring) {
        if (bind.mainIsCanInputMonitoring(prompt: false)) {
          watchIsInputMonitoring = false;
          // Do not notify for now.
          // Monitoring may not take effect until the process is restarted.
          // rustDeskWinManager.call(
          //     WindowType.RemoteDesktop, kWindowDisableGrabKeyboard, '');
          setState(() {});
        }
      }
      if (watchIsCanRecordAudio) {
        if (isMacOS) {
          Future.microtask(() async {
            if ((await osxCanRecordAudio() ==
                PermissionAuthorizeType.authorized)) {
              watchIsCanRecordAudio = false;
              setState(() {});
            }
          });
        } else {
          watchIsCanRecordAudio = false;
          setState(() {});
        }
      }
      // Continuous svcStatus / videoConnCount updates (was OnlineStatusWidget).
      await _pollConnectStatus();
      final startError = raatikRetainedStartError(_serviceStartError,
          wasRunning: wasRunning,
          running: running,
          status: stateGlobal.svcStatus.value);
      if (mounted && startError != _serviceStartError) {
        setState(() => _serviceStartError = startError);
      }
      _trackUnreachableServer();
    });
  }

  void _applyPageVisibility(bool visible) {
    final becameHidden = _pageVisible && !visible;
    final becameShown = !_pageVisible && visible;
    _pageVisible = visible;
    if (!visible) {
      _updateTimer?.cancel();
      _updateTimer = null;
      if (becameHidden) _pauseServiceStartTimers();
      return;
    }
    _startPolling();
    if (becameShown) _resumeServiceStartTimers();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _applyPageVisibility(RaatikPageVisibility.of(context));
  }

  @override
  void initState() {
    super.initState();
    if (isWindows) raatikUpdates.scheduleStartupCheck();
    _pollOsService();
    bind.mainGetVersion().then((version) {
      if (mounted) setState(() => _version = version);
    });
    Get.put<RxBool>(svcStopped, tag: 'stop-service');
    rustDeskWinManager.registerActiveWindowListener(onActiveWindowChanged);

    screenToMap(window_size.Screen screen) => {
          'frame': {
            'l': screen.frame.left,
            't': screen.frame.top,
            'r': screen.frame.right,
            'b': screen.frame.bottom,
          },
          'visibleFrame': {
            'l': screen.visibleFrame.left,
            't': screen.visibleFrame.top,
            'r': screen.visibleFrame.right,
            'b': screen.visibleFrame.bottom,
          },
          'scaleFactor': screen.scaleFactor,
        };

    bool isChattyMethod(String methodName) {
      switch (methodName) {
        case kWindowBumpMouse:
          return true;
      }

      return false;
    }

    rustDeskWinManager.setMethodHandler((call, fromWindowId) async {
      if (!isChattyMethod(call.method)) {
        debugPrint(
            "[Main] call ${call.method} with args ${call.arguments} from window $fromWindowId");
      }
      if (call.method == kWindowMainWindowOnTop) {
        windowOnTop(null);
      } else if (call.method == kWindowRefreshCurrentUser) {
        gFFI.userModel.refreshCurrentUser();
      } else if (call.method == kWindowGetScreenList) {
        return jsonEncode(
            (await window_size.getScreenList()).map(screenToMap).toList());
      } else if (call.method == kWindowActionRebuild) {
        reloadCurrentWindow();
      } else if (call.method == kWindowEventShow) {
        await rustDeskWinManager.registerActiveWindow(call.arguments["id"]);
      } else if (call.method == kWindowEventHide) {
        await rustDeskWinManager.unregisterActiveWindow(call.arguments['id']);
      } else if (call.method == kWindowConnect) {
        await connectMainDesktop(
          call.arguments['id'],
          isFileTransfer: call.arguments['isFileTransfer'],
          isViewCamera: call.arguments['isViewCamera'],
          isTerminal: call.arguments['isTerminal'],
          isTcpTunneling: call.arguments['isTcpTunneling'],
          isRDP: call.arguments['isRDP'],
          password: call.arguments['password'],
          forceRelay: call.arguments['forceRelay'],
          connToken: call.arguments['connToken'],
          loginMethod: call.arguments['loginMethod'] ?? '',
        );
      } else if (call.method == kWindowBumpMouse) {
        return RdPlatformChannel.instance
            .bumpMouse(dx: call.arguments['dx'], dy: call.arguments['dy']);
      } else if (call.method == kWindowEventMoveTabToNewWindow) {
        final args = call.arguments.split(',');
        int? windowId;
        try {
          windowId = int.parse(args[0]);
        } catch (e) {
          debugPrint("Failed to parse window id '${call.arguments}': $e");
        }
        WindowType? windowType;
        try {
          windowType = WindowType.values.byName(args[3]);
        } catch (e) {
          debugPrint("Failed to parse window type '${call.arguments}': $e");
        }
        if (windowId != null && windowType != null) {
          await rustDeskWinManager.moveTabToNewWindow(
              windowId, args[1], args[2], windowType);
        }
      } else if (call.method == kWindowEventOpenMonitorSession) {
        final args = jsonDecode(call.arguments);
        final windowId = args['window_id'] as int;
        final peerId = args['peer_id'] as String;
        final display = args['display'] as int;
        final displayCount = args['display_count'] as int;
        final windowType = args['window_type'] as int;
        final screenRect = parseParamScreenRect(args);
        await rustDeskWinManager.openMonitorSession(
            windowId, peerId, display, displayCount, screenRect, windowType);
      } else if (call.method == kWindowEventRemoteWindowCoords) {
        final windowId = int.tryParse(call.arguments);
        if (windowId != null) {
          return jsonEncode(
              await rustDeskWinManager.getOtherRemoteWindowCoords(windowId));
        }
      }
    });
    _uniLinksSubscription = listenUniLinks();

    if (bind.isIncomingOnly()) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _updateWindowSize();
      });
    }
    WidgetsBinding.instance.addObserver(this);
  }

  _updateWindowSize() {
    RenderObject? renderObject = _childKey.currentContext?.findRenderObject();
    if (renderObject == null) {
      return;
    }
    if (renderObject is RenderBox) {
      final size = renderObject.size;
      if (size != imcomingOnlyHomeSize) {
        imcomingOnlyHomeSize = size;
        windowManager.setSize(getIncomingOnlyHomeSize());
      }
    }
  }

  @override
  void dispose() {
    _uniLinksSubscription?.cancel();
    _hiddenIdentifier.dispose();
    Get.delete<RxBool>(tag: 'stop-service');
    _updateTimer?.cancel();
    _serviceStartTimeout?.cancel();
    _serviceStartPending = false;
    _interruptServiceStartPoll();
    _signalServiceStartResume();
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    super.didChangeAppLifecycleState(state);
    if (state == AppLifecycleState.resumed) {
      shouldBeBlocked(_block, canBeBlocked);
    }
  }
}

void setPasswordDialog({VoidCallback? notEmptyCallback}) async {
  final p0 = TextEditingController(text: "");
  final p1 = TextEditingController(text: "");
  var errMsg0 = "";
  var errMsg1 = "";
  final localPasswordSet =
      (await bind.mainGetCommon(key: "local-permanent-password-set")) == "true";
  final permanentPasswordSet =
      (await bind.mainGetCommon(key: "permanent-password-set")) == "true";
  final presetPassword = permanentPasswordSet && !localPasswordSet;
  var canSubmit = false;
  final RxString rxPass = "".obs;
  final rules = [
    DigitValidationRule(),
    UppercaseValidationRule(),
    LowercaseValidationRule(),
    // SpecialCharacterValidationRule(),
    MinCharactersValidationRule(8),
  ];
  final maxLength = bind.mainMaxEncryptLen();
  final statusTip = localPasswordSet
      ? translate('password-hidden-tip')
      : (presetPassword ? translate('preset-password-in-use-tip') : '');
  final showStatusTipOnMobile =
      statusTip.isNotEmpty && !isDesktop && !isWebDesktop;

  gFFI.dialogManager.show((setState, close, context) {
    updateCanSubmit() {
      canSubmit = p0.text.trim().isNotEmpty || p1.text.trim().isNotEmpty;
    }

    submit() async {
      if (!canSubmit) {
        return;
      }
      setState(() {
        errMsg0 = "";
        errMsg1 = "";
      });
      final pass = p0.text.trim();
      if (pass.isNotEmpty) {
        final Iterable violations = rules.where((r) => !r.validate(pass));
        if (violations.isNotEmpty) {
          setState(() {
            errMsg0 =
                '${translate('Prompt')}: ${violations.map((r) => r.name).join(', ')}';
          });
          return;
        }
      }
      if (p1.text.trim() != pass) {
        setState(() {
          errMsg1 =
              '${translate('Prompt')}: ${translate("The confirmation is not identical.")}';
        });
        return;
      }
      final ok = await bind.mainSetPermanentPasswordWithResult(password: pass);
      if (!ok) {
        setState(() {
          errMsg0 = '${translate('Prompt')}: ${translate("Failed")}';
        });
        return;
      }
      if (pass.isNotEmpty) {
        notEmptyCallback?.call();
      }
      close();
    }

    return CustomAlertDialog(
      title: Row(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          Icon(Icons.key, color: MyTheme.accent),
          Padding(
            padding: const EdgeInsetsDirectional.only(start: 10),
            child: Text(translate("Set Password")),
          ),
        ],
      ),
      content: ConstrainedBox(
        constraints: const BoxConstraints(minWidth: 500),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SizedBox(
              height: showStatusTipOnMobile ? 0.0 : 6.0,
            ),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    obscureText: true,
                    decoration: InputDecoration(
                        labelText: translate('Password'),
                        errorText: errMsg0.isNotEmpty ? errMsg0 : null),
                    controller: p0,
                    autofocus: true,
                    onChanged: (value) {
                      rxPass.value = value.trim();
                      setState(() {
                        errMsg0 = '';
                        updateCanSubmit();
                      });
                    },
                    maxLength: maxLength,
                  ).workaroundFreezeLinuxMint(),
                ),
              ],
            ),
            Row(
              children: [
                Expanded(child: PasswordStrengthIndicator(password: rxPass)),
              ],
            ).marginOnly(top: 2, bottom: showStatusTipOnMobile ? 2 : 8),
            SizedBox(
              height: showStatusTipOnMobile ? 0.0 : 8.0,
            ),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    obscureText: true,
                    decoration: InputDecoration(
                        labelText: translate('Confirmation'),
                        errorText: errMsg1.isNotEmpty ? errMsg1 : null),
                    controller: p1,
                    onChanged: (value) {
                      setState(() {
                        errMsg1 = '';
                        updateCanSubmit();
                      });
                    },
                    maxLength: maxLength,
                  ).workaroundFreezeLinuxMint(),
                ),
              ],
            ),
            if (statusTip.isNotEmpty)
              Row(
                children: [
                  Padding(
                    padding: const EdgeInsetsDirectional.only(end: 6),
                    child: Icon(Icons.info, color: Colors.amber, size: 18),
                  ),
                  Expanded(
                      child: Text(
                    statusTip,
                    style: const TextStyle(fontSize: 13, height: 1.1),
                  ))
                ],
              ).marginOnly(top: 6, bottom: 2),
            SizedBox(
              height: showStatusTipOnMobile ? 0.0 : 8.0,
            ),
            Obx(() => Wrap(
                  runSpacing: showStatusTipOnMobile ? 2.0 : 8.0,
                  spacing: 4,
                  children: rules.map((e) {
                    var checked = e.validate(rxPass.value.trim());
                    return Chip(
                        label: Text(
                          e.name,
                          style: TextStyle(
                              color: checked
                                  ? const Color(0xFF0A9471)
                                  : Color.fromARGB(255, 198, 86, 157)),
                        ),
                        backgroundColor: checked
                            ? const Color(0xFFD0F7ED)
                            : Color.fromARGB(255, 247, 205, 232));
                  }).toList(),
                ))
          ],
        ),
      ),
      actions: (() {
        final cancelButton = dialogButton(
          "Cancel",
          icon: Icon(Icons.close_rounded),
          onPressed: close,
          isOutline: true,
        );
        final removeButton = dialogButton(
          "Remove",
          icon: Icon(Icons.delete_outline_rounded),
          onPressed: () async {
            setState(() {
              errMsg0 = "";
              errMsg1 = "";
            });
            final ok =
                await bind.mainSetPermanentPasswordWithResult(password: "");
            if (!ok) {
              setState(() {
                errMsg0 = '${translate('Prompt')}: ${translate("Failed")}';
              });
              return;
            }
            close();
          },
          buttonStyle: ButtonStyle(
              backgroundColor: MaterialStatePropertyAll(Colors.red)),
        );
        final okButton = dialogButton(
          "OK",
          icon: Icon(Icons.done_rounded),
          onPressed: canSubmit ? submit : null,
        );
        if (!isDesktop && !isWebDesktop && localPasswordSet) {
          return [
            Align(
              alignment: AlignmentDirectional.centerEnd,
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: AlignmentDirectional.centerEnd,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    cancelButton,
                    const SizedBox(width: 4),
                    removeButton,
                    const SizedBox(width: 4),
                    okButton,
                  ],
                ),
              ),
            ),
          ];
        }
        return [
          cancelButton,
          if (localPasswordSet) removeButton,
          okButton,
        ];
      })(),
      onSubmit: canSubmit ? submit : null,
      onCancel: close,
    );
  });
}
