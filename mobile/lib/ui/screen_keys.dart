import 'package:flutter/material.dart';

import '../state/remote.dart';
import 'look.dart';

const _modifiers = [('Ctrl', 'ctrl', 'Control'), ('Alt', 'alt', 'Alt'), ('Shift', 'shift', 'Shift')];

const _keys = [
  ('Esc', 'esc', 'Escape'),
  ('Tab', 'tab', 'Tab'),
  ('Win', 'win', 'Windows key'),
  ('←', 'left', 'Left arrow'),
  ('↑', 'up', 'Up arrow'),
  ('↓', 'down', 'Down arrow'),
  ('→', 'right', 'Right arrow'),
  ('Del', 'delete', 'Delete'),
  ('Home', 'home', 'Home'),
  ('End', 'end', 'End'),
  ('PgUp', 'pageup', 'Page up'),
  ('PgDn', 'pagedown', 'Page down'),
];

class ScreenKeys extends StatelessWidget {
  const ScreenKeys({super.key, required this.remote});

  final RemoteScreen remote;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: Tone.side,
    child: SizedBox(
      height: Extent.touch,
      child: ListView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: Gap.xs),
        children: [
          for (final (label, name, words) in _modifiers)
            _Key(label: label, words: words, armed: remote.modifiers.contains(name), onTap: () => remote.arm(name)),
          for (final (label, name, words) in _keys) _Key(label: label, words: words, onTap: () => remote.key(name)),
          for (var f = 1; f <= 12; f++) _Key(label: 'F$f', words: 'F $f', onTap: () => remote.key('f$f')),
        ],
      ),
    ),
  );
}

class _Key extends StatelessWidget {
  const _Key({required this.label, required this.words, required this.onTap, this.armed});

  final String label;
  final String words;
  final VoidCallback onTap;
  final bool? armed;

  @override
  Widget build(BuildContext context) => Semantics(
    label: words,
    button: true,
    toggled: armed,
    excludeSemantics: true,
    onTap: onTap,
    child: TextButton(
      onPressed: onTap,
      style: ButtonStyle(
        padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: Gap.s)),
        backgroundColor: WidgetStatePropertyAll(armed ?? false ? Tone.button : null),
      ),
      child: Text(
        label,
        textScaler: MediaQuery.textScalerOf(context).clamp(maxScaleFactor: 1.3),
        style: Type.label.copyWith(fontSize: 14, color: armed ?? false ? Tone.onButton : Tone.text),
      ),
    ),
  );
}
