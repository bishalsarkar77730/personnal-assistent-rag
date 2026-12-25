import 'package:flutter/material.dart';

import '../state/nova.dart';
import 'chat_stage.dart';
import 'core_view.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

const _suggestions = [
  (Glyph.volume, 'Volume 40 kar do', 'Changes the PC’s volume'),
  (Glyph.file, 'Resume wali PDF dhoondo', 'Looks through your folders'),
  (Glyph.music, 'कोई अच्छा गाना चला दो', 'Plays music on the PC'),
  (Glyph.cloud, 'Aaj ka mausam kaisa hai?', 'Checks the weather'),
];

String greetingAt(DateTime now) => switch (now.hour) {
  >= 5 && < 12 => 'Good morning',
  >= 12 && < 17 => 'Good afternoon',
  _ => 'Good evening',
};

class Opening extends StatelessWidget {
  const Opening({super.key, required this.nova, required this.side, required this.onSuggestion});

  final Nova nova;
  final double side;
  final void Function(String phrase) onSuggestion;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, size) {
      final room = size.maxHeight;
      final wide = size.maxWidth - side * 2 >= 560;
      final text = MediaQuery.textScalerOf(context).scale(1);
      final core = room < 320 ? 0.0 : (room - (wide ? 270 : 396) * text).clamp(120.0, 300.0);
      return SingleChildScrollView(
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: room, minWidth: size.maxWidth),
          child: Padding(
            padding: EdgeInsets.fromLTRB(side, Gap.s, side, Gap.l),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                if (core > 0) ...[
                  CustomPaint(
                    painter: const DotGridPainter(),
                    foregroundPainter: const TickPainter(),
                    child: SizedBox(
                      width: core * 1.36,
                      height: core,
                      child: Center(
                        child: CoreView(size: core, state: nova.mood, level: nova.level, assemble: true),
                      ),
                    ),
                  ),
                  const SizedBox(height: Gap.m),
                ],
                StageLabel(nova: nova),
                const SizedBox(height: Gap.m),
                Semantics(
                  header: true,
                  child: Text(greetingAt(DateTime.now()), textAlign: TextAlign.center, style: Type.greeting),
                ),
                const SizedBox(height: 2),
                const Text('Speak or type in Hindi or English. Your PC does it.', textAlign: TextAlign.center, style: Type.soft),
                const SizedBox(height: 20),
                if (wide)
                  for (var at = 0; at < _suggestions.length; at += 2)
                    Padding(
                      padding: const EdgeInsets.only(bottom: Gap.s),
                      child: Row(
                        children: [
                          Expanded(child: _Suggestion(_suggestions[at], onSuggestion)),
                          const SizedBox(width: Gap.s),
                          Expanded(child: _Suggestion(_suggestions[at + 1], onSuggestion)),
                        ],
                      ),
                    )
                else
                  for (final suggestion in _suggestions)
                    Padding(
                      padding: const EdgeInsets.only(bottom: Gap.s),
                      child: _Suggestion(suggestion, onSuggestion),
                    ),
              ],
            ),
          ),
        ),
      );
    },
  );
}

class _Suggestion extends StatelessWidget {
  const _Suggestion(this.suggestion, this.onTap);

  final (Glyph, String, String) suggestion;
  final void Function(String phrase) onTap;

  @override
  Widget build(BuildContext context) {
    final (glyph, phrase, effect) = suggestion;
    return TextButton(
      onPressed: () => onTap(phrase),
      style: ButtonStyle(
        backgroundColor: const WidgetStatePropertyAll(Tone.raised),
        padding: const WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: 14, vertical: 9)),
        shape: WidgetStateProperty.resolveWith(
          (states) => focusable(
            states,
            radius: Round.card,
            side: const BorderSide(color: Tone.line),
          ),
        ),
      ),
      child: Row(
        children: [
          GlyphView(glyph, color: Tone.textSoft),
          const SizedBox(width: 14),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(phrase, style: Type.label),
                Text(effect, style: Type.meta),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
