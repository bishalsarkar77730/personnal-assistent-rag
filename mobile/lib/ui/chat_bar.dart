import 'package:flutter/material.dart';

import '../link/link.dart';
import '../state/nova.dart';
import '../state/words.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

class _Bar extends StatelessWidget {
  const _Bar({required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: const BoxDecoration(
      border: Border(bottom: BorderSide(color: Tone.line)),
    ),
    child: ConstrainedBox(
      constraints: const BoxConstraints(minHeight: Extent.bar),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(Gap.l, Gap.xs, Gap.xs, Gap.xs),
        child: Row(children: children),
      ),
    ),
  );
}

class ChatBar extends StatelessWidget {
  const ChatBar({super.key, required this.nova, required this.onSettings});

  final Nova nova;
  final VoidCallback onSettings;

  Color get _dot => switch (nova.status) {
    LinkStatus.online => Tone.success,
    LinkStatus.connecting => Tone.amber,
    _ => Tone.danger,
  };

  @override
  Widget build(BuildContext context) {
    final name = nova.pc?.name ?? 'Your PC';
    return _Bar(
      children: [
        const NovaMark(size: 28),
        const SizedBox(width: Gap.m),
        Expanded(
          child: MergeSemantics(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name, maxLines: 1, overflow: TextOverflow.ellipsis, style: Type.label.copyWith(height: 1.25)),
                Row(
                  children: [
                    LiveDot(color: _dot, size: 6),
                    const SizedBox(width: 6),
                    Flexible(
                      child: Text(statusWords(nova.status), maxLines: 1, overflow: TextOverflow.ellipsis, style: Type.meta),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
        const SizedBox(width: Gap.s),
        if (nova.online) _Telemetry(nova: nova),
        IconAction(Glyph.settings, label: 'Settings', onPressed: onSettings),
      ],
    );
  }
}

class _Telemetry extends StatelessWidget {
  const _Telemetry({required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final health = nova.talk.health;
    if (health == null) return const SizedBox.shrink();
    final battery = health.battery;
    final cpu = health.cpu?.round();
    final style = Type.data.copyWith(color: Tone.textSoft, fontSize: 11.5, height: 1.35);
    return Semantics(
      label: [
        if (battery != null) 'Battery $battery percent${health.charging ? ', charging' : ''}',
        if (cpu != null) 'Processor $cpu percent',
      ].join('. '),
      excludeSemantics: true,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          if (battery != null) Text('BAT ${'$battery'.padLeft(3)}%', style: style),
          if (cpu != null) Text('CPU ${'$cpu'.padLeft(3)}%', style: style),
        ],
      ),
    );
  }
}

class SettingsBar extends StatelessWidget {
  const SettingsBar({super.key, required this.onBack});

  final VoidCallback onBack;

  @override
  Widget build(BuildContext context) => _Bar(
    children: [
      Transform.translate(
        offset: const Offset(-Gap.m, 0),
        child: IconAction(Glyph.back, label: 'Back', color: Tone.text, onPressed: onBack),
      ),
      Expanded(
        child: Semantics(header: true, child: const Text('Settings', style: Type.heading)),
      ),
    ],
  );
}
