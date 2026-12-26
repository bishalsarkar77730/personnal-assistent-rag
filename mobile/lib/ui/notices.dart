import 'dart:async';

import 'package:flutter/material.dart';

import '../link/link.dart';
import '../state/nova.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

class Notices extends StatelessWidget {
  const Notices({super.key, required this.nova, required this.side});

  final Nova nova;
  final double side;

  @override
  Widget build(BuildContext context) {
    final notice = nova.notice;
    final trouble = _trouble(context);
    if (notice == null && trouble == null) return const SizedBox.shrink();
    return SingleChildScrollView(
      padding: EdgeInsets.fromLTRB(side - Gap.xs, 0, side - Gap.xs, Gap.s),
      child: Column(
        children: [
          ?trouble,
          if (notice != null)
            _Bar(
              body: notice.text,
              problem: notice.problem,
              onClose: nova.dismissNotice,
              closeLabel: 'Dismiss',
              actions: [if (notice.fix != NoticeFix.none) TextAction('Open settings', onPressed: () => unawaited(nova.fixNotice()))],
            ),
        ],
      ),
    );
  }

  Widget? _trouble(BuildContext context) {
    final name = nova.pc?.name ?? 'Your PC';
    return switch (nova.status) {
      LinkStatus.unreachable => _Bar(
        title: '$name is not reachable',
        body: nova.onTheRoad
            ? 'Nova keeps trying. Check that the PC is on and awake, that Nova is open, and that Tailscale is connected on both.'
            : 'Nova keeps trying. Check that the PC is on and awake, that Nova is open, and that both are on the same Wi-Fi or use Tailscale.',
        problem: true,
        actions: [TextAction('Try now', onPressed: nova.connectNow)],
      ),
      LinkStatus.noNetwork => _Bar(
        title: 'This phone is not on Wi-Fi',
        body: 'Connect to the same Wi-Fi as $name. To use it from anywhere, sign in to Tailscale on both and connect here once at home.',
        problem: true,
        actions: [
          TextAction('Wi-Fi settings', onPressed: () => unawaited(nova.phone.openWifi())),
          TextAction('Try now', onPressed: nova.connectNow),
        ],
      ),
      LinkStatus.certificateChanged => _Bar(
        title: 'Connection refused for your safety',
        body:
            'The PC that answered does not have the identity this phone paired with. Nova may have been reinstalled there, or another device is pretending to be $name. '
            'Nothing was sent. If you reinstalled Nova, forget this PC in Settings and pair again.',
        problem: true,
        actions: [
          TextAction('Try again', onPressed: nova.connectNow),
          TextAction('Forget this PC', color: Tone.danger, onPressed: () => unawaited(nova.forget())),
        ],
      ),
      LinkStatus.wrongVersion => _Bar(
        title: 'This app and the PC do not match',
        body: 'Update Nova on the PC and this app, then try again.',
        problem: true,
        actions: [TextAction('Try again', onPressed: nova.connectNow)],
      ),
      _ => null,
    };
  }
}

class NoticeCard extends StatelessWidget {
  const NoticeCard({super.key, required this.title, required this.body});

  final String title;
  final String body;

  @override
  Widget build(BuildContext context) => _Bar(title: title, body: body, problem: true);
}

class _Bar extends StatelessWidget {
  const _Bar({this.title, required this.body, this.problem = false, this.onClose, this.closeLabel = 'Dismiss', this.actions = const []});

  final String? title;
  final String body;
  final bool problem;
  final VoidCallback? onClose;
  final String closeLabel;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final heading = title;
    final close = onClose;
    final glyph = problem ? Glyph.alert : Glyph.info;
    final color = problem ? Tone.danger : Tone.textSoft;
    return Padding(
      padding: const EdgeInsets.only(top: Gap.s),
      child: Raised(
        strong: true,
        padding: EdgeInsets.fromLTRB(
          14,
          close == null ? Gap.m : Gap.xs,
          close == null ? 14 : Gap.xs,
          actions.isEmpty ? (close == null ? Gap.m : Gap.xs) : Gap.xs,
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(
              padding: EdgeInsets.only(top: close == null ? 1 : 14),
              child: GlyphView(glyph, color: color),
            ),
            const SizedBox(width: Gap.m),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Padding(
                    padding: EdgeInsets.symmetric(vertical: close == null ? 0 : 13),
                    child: Semantics(
                      liveRegion: true,
                      container: true,
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          if (heading != null) Text(heading, style: Type.label),
                          if (body.isNotEmpty) Text(body, style: heading == null ? Type.soft.copyWith(color: Tone.text) : Type.soft),
                        ],
                      ),
                    ),
                  ),
                  if (actions.isNotEmpty)
                    Transform.translate(
                      offset: Offset(-Gap.s, close == null ? 0 : -Gap.s),
                      child: Wrap(spacing: Gap.xs, children: actions),
                    ),
                ],
              ),
            ),
            if (close != null) IconAction(Glyph.close, label: closeLabel, onPressed: close),
          ],
        ),
      ),
    );
  }
}
