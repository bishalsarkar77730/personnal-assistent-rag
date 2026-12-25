import 'dart:async';

import 'package:flutter/material.dart';

import '../core/frames.dart';
import '../state/nova.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

Future<void> showControls(BuildContext context, Nova nova) => showModalBottomSheet<void>(
  context: context,
  isScrollControlled: true,
  useSafeArea: true,
  constraints: const BoxConstraints(maxWidth: 560),
  builder: (context) => ListenableBuilder(
    listenable: nova,
    builder: (context, _) => SingleChildScrollView(
      padding: EdgeInsets.fromLTRB(Gap.l, Gap.s, Gap.l, Gap.l + MediaQuery.paddingOf(context).bottom),
      child: Column(
        children: [
          Row(
            children: [
              Expanded(
                child: Semantics(header: true, child: const Text('Quick controls', style: Type.title)),
              ),
              IconAction(Glyph.close, label: 'Close', onPressed: () => Navigator.pop(context)),
            ],
          ),
          ControlsPanel(nova: nova),
        ],
      ),
    ),
  ),
);

class ControlsPanel extends StatelessWidget {
  const ControlsPanel({super.key, required this.nova});

  final Nova nova;

  int? _value(List<PcAction> actions) {
    int? value;
    for (final MapEntry(:key, value: outcome) in nova.outcomes.entries) {
      if (actions.contains(key) && outcome.value != null) value = outcome.value;
    }
    return value;
  }

  @override
  Widget build(BuildContext context) {
    final latest = nova.outcomes.values.lastOrNull;
    final (words, color) = !nova.online
        ? ('Your PC is not connected', Tone.textSoft)
        : latest == null
        ? ('Everything here acts on the PC', Tone.textSoft)
        : (latest.waiting ? 'Asking the PC' : latest.text ?? '', latest.problem ? Tone.danger : Tone.textSoft);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 22),
          child: Semantics(
            liveRegion: true,
            child: Text(words, style: Type.soft.copyWith(color: color)),
          ),
        ),
        const SizedBox(height: Gap.m),
        Raised(
          padding: EdgeInsets.zero,
          child: Column(
            children: [
              _Level(
                glyph: Glyph.volume,
                label: 'Volume',
                value: _value(const [PcAction.volumeDown, PcAction.volumeUp, PcAction.mute]),
                buttons: [
                  _Tool(nova: nova, action: PcAction.mute, glyph: Glyph.mute, label: 'Mute or unmute'),
                  _Tool(nova: nova, action: PcAction.volumeDown, glyph: Glyph.minus, label: 'Volume down'),
                  _Tool(nova: nova, action: PcAction.volumeUp, glyph: Glyph.plus, label: 'Volume up'),
                ],
              ),
              const Hairline(),
              _Level(
                glyph: Glyph.brightness,
                label: 'Brightness',
                value: _value(const [PcAction.brightnessDown, PcAction.brightnessUp]),
                buttons: [
                  _Tool(nova: nova, action: PcAction.brightnessDown, glyph: Glyph.minus, label: 'Brightness down'),
                  _Tool(nova: nova, action: PcAction.brightnessUp, glyph: Glyph.plus, label: 'Brightness up'),
                ],
              ),
            ],
          ),
        ),
        const SizedBox(height: Gap.m),
        _Tiles(
          tiles: [
            _Tile(nova: nova, action: PcAction.previous, glyph: Glyph.previous, label: 'Previous'),
            _Tile(nova: nova, action: PcAction.playPause, glyph: Glyph.playPause, label: 'Play or pause'),
            _Tile(nova: nova, action: PcAction.next, glyph: Glyph.next, label: 'Next'),
          ],
        ),
        const SizedBox(height: Gap.s),
        _Tiles(
          tiles: [
            _Tile(nova: nova, action: PcAction.lock, glyph: Glyph.lock, label: 'Lock'),
            _Tile(nova: nova, action: PcAction.screenshot, glyph: Glyph.screenshot, label: 'Screenshot'),
            _Tile(nova: nova, action: PcAction.showDesktop, glyph: Glyph.desktop, label: 'Desktop', semantics: 'Show the desktop'),
          ],
        ),
      ],
    );
  }
}

class _Level extends StatelessWidget {
  const _Level({required this.glyph, required this.label, required this.value, required this.buttons});

  final Glyph glyph;
  final String label;
  final int? value;
  final List<Widget> buttons;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(14, 10, 10, 10),
    child: SizedBox(
      width: double.infinity,
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        runSpacing: Gap.s,
        children: [
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              GlyphView(glyph, color: Tone.textSoft),
              const SizedBox(width: Gap.m),
              Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(label, style: Type.label),
                  Text(value == null ? 'Not read yet' : '$value%', style: value == null ? Type.meta : Type.data),
                ],
              ),
            ],
          ),
          Wrap(spacing: 6, children: buttons),
        ],
      ),
    ),
  );
}

class _Tool extends StatelessWidget {
  const _Tool({required this.nova, required this.action, required this.glyph, required this.label});

  final Nova nova;
  final PcAction action;
  final Glyph glyph;
  final String label;

  @override
  Widget build(BuildContext context) =>
      IconAction(glyph, label: label, fill: Tone.hover, color: Tone.text, onPressed: nova.online ? () => nova.act(action) : null);
}

class _Tiles extends StatelessWidget {
  const _Tiles({required this.tiles});

  final List<Widget> tiles;

  @override
  Widget build(BuildContext context) => IntrinsicHeight(
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final (at, tile) in tiles.indexed) ...[if (at > 0) const SizedBox(width: Gap.s), Expanded(child: tile)],
      ],
    ),
  );
}

class _Tile extends StatelessWidget {
  const _Tile({required this.nova, required this.action, required this.glyph, required this.label, this.semantics});

  final Nova nova;
  final PcAction action;
  final Glyph glyph;
  final String label;
  final String? semantics;

  @override
  Widget build(BuildContext context) {
    final press = nova.online ? () => nova.act(action) : null;
    return TextButton(
      onPressed: press,
      style: ButtonStyle(
        backgroundColor: const WidgetStatePropertyAll(Tone.fill),
        padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: Gap.xs, vertical: Gap.m)),
        shape: WidgetStateProperty.resolveWith(
          (states) => focusable(
            states,
            radius: Round.card,
            side: const BorderSide(color: Tone.line),
          ),
        ),
      ),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          GlyphView(glyph, size: 22, color: press == null ? Tone.lineStrong : Tone.text),
          const SizedBox(height: 6),
          Text(
            label,
            semanticsLabel: semantics,
            textAlign: TextAlign.center,
            style: Type.meta.copyWith(color: press == null ? Tone.textSoft : Tone.text),
          ),
        ],
      ),
    );
  }
}

void openControls(BuildContext context, Nova nova) => unawaited(showControls(context, nova));
