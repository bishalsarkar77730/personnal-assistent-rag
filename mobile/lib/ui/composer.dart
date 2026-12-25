import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/frames.dart';
import '../platform/store.dart';
import '../state/nova.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

class Composer extends StatefulWidget {
  const Composer({
    super.key,
    required this.nova,
    required this.entry,
    required this.focus,
    required this.tight,
    required this.lines,
    this.onControls,
  });

  final Nova nova;
  final TextEditingController entry;
  final FocusNode focus;
  final bool tight;
  final int lines;
  final VoidCallback? onControls;

  @override
  State<Composer> createState() => _ComposerState();
}

class _ComposerState extends State<Composer> {
  @override
  void initState() {
    super.initState();
    widget.entry.addListener(_changed);
    widget.focus.addListener(_changed);
  }

  @override
  void dispose() {
    widget.entry.removeListener(_changed);
    widget.focus.removeListener(_changed);
    super.dispose();
  }

  void _changed() => setState(() {});

  void _send() {
    if (widget.nova.say(widget.entry.text)) widget.entry.clear();
  }

  void _speak() {
    unawaited(HapticFeedback.lightImpact());
    unawaited(widget.nova.speak());
  }

  @override
  Widget build(BuildContext context) {
    final nova = widget.nova;
    final hearing = nova.hearing != Hearing.off;
    final busy = nova.talk.busy || nova.voiceSpeaking;
    final focused = widget.focus.hasFocus && !hearing;
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Tone.raised,
        borderRadius: Round.composer,
        border: Border.all(color: focused ? Tone.accent : Tone.lineStrong),
      ),
      child: ClipRRect(
        borderRadius: Round.composer,
        child: Material(
          type: MaterialType.transparency,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Sweep(active: busy),
              if (hearing) _Hearing(nova: nova, lines: widget.lines, onDone: _speak) else ..._writing(nova, busy),
            ],
          ),
        ),
      ),
    );
  }

  List<Widget> _writing(Nova nova, bool busy) {
    final tight = widget.tight;
    final written = widget.entry.text.trim().isNotEmpty;
    final controls = widget.onControls;
    final stop = IconAction(Glyph.stop, label: 'Stop', color: Tone.text, fill: Tone.hover, onPressed: nova.stop);
    final main = _MainButton(written: written, extent: tight ? Extent.touch : 56, onSend: _send, onSpeak: _speak);
    return [
      Padding(
        key: const ValueKey('entry'),
        padding: EdgeInsets.fromLTRB(tight && controls != null ? 6 : 14, tight ? 4 : 0, tight ? 6 : 14, tight ? 6 : 0),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            if (tight && controls != null) IconAction(Glyph.controls, label: 'Quick controls', onPressed: controls),
            Expanded(key: const ValueKey('field'), child: _field()),
            if (tight) ...[
              if (busy) ...[const SizedBox(width: Gap.s), stop],
              const SizedBox(width: Gap.s),
              main,
            ],
          ],
        ),
      ),
      if (!tight)
        Padding(
          padding: const EdgeInsets.fromLTRB(6, 0, 8, 8),
          child: Row(
            children: [
              if (controls != null) IconAction(Glyph.controls, label: 'Quick controls', onPressed: controls),
              Expanded(
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: _LanguageButton(nova: nova),
                ),
              ),
              if (busy) ...[stop, const SizedBox(width: Gap.s)],
              main,
            ],
          ),
        ),
    ];
  }

  Widget _field() => Semantics(
    label: 'Message to Nova',
    child: TextField(
      controller: widget.entry,
      focusNode: widget.focus,
      minLines: 1,
      maxLines: widget.lines,
      maxLength: longestMessage,
      buildCounter: (_, {required currentLength, required isFocused, required maxLength}) => null,
      keyboardType: TextInputType.multiline,
      textInputAction: TextInputAction.send,
      textCapitalization: TextCapitalization.sentences,
      onEditingComplete: _send,
      style: Type.talk.copyWith(height: 1.4),
      decoration: InputDecoration(
        isDense: true,
        border: InputBorder.none,
        hintText: 'Ask, or tell your PC what to do',
        hintMaxLines: 1,
        hintStyle: Type.talk.copyWith(height: 1.4, color: Tone.textSoft, overflow: TextOverflow.ellipsis),
        contentPadding: const EdgeInsets.symmetric(vertical: 13),
        constraints: const BoxConstraints(minHeight: Extent.touch),
      ),
    ),
  );
}

class _MainButton extends StatelessWidget {
  const _MainButton({required this.written, required this.extent, required this.onSend, required this.onSpeak});

  final bool written;
  final double extent;
  final VoidCallback onSend;
  final VoidCallback onSpeak;

  @override
  Widget build(BuildContext context) => IconAction(
    written ? Glyph.send : Glyph.mic,
    label: written ? 'Send' : 'Speak',
    round: true,
    extent: extent,
    glyphSize: extent > 50 ? 25 : 22,
    color: Tone.onButton,
    fill: Tone.button,
    onPressed: written ? onSend : onSpeak,
  );
}

class _LanguageButton extends StatelessWidget {
  const _LanguageButton({required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final now = nova.language;
    final next = SpeechLanguage.values[(now.index + 1) % SpeechLanguage.values.length];
    void change() => unawaited(nova.chooseLanguage(next));
    return Semantics(
      label: 'You speak ${now.full}. Change to ${next.full}',
      button: true,
      excludeSemantics: true,
      onTap: change,
      child: TextButton(
        onPressed: change,
        style: const ButtonStyle(padding: WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: 10))),
        child: Text(
          now.short,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Type.label.copyWith(fontSize: 14, color: Tone.textSoft),
        ),
      ),
    );
  }
}

class _Hearing extends StatelessWidget {
  const _Hearing({required this.nova, required this.lines, required this.onDone});

  final Nova nova;
  final int lines;
  final VoidCallback onDone;

  @override
  Widget build(BuildContext context) {
    final waiting = nova.heard.isEmpty;
    final listening = nova.hearing == Hearing.listening;
    return Padding(
      padding: const EdgeInsets.fromLTRB(14, 12, 14, 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Semantics(
            liveRegion: waiting,
            child: Text(
              waiting ? (listening ? 'Listening in ${nova.language.full}' : 'Starting the microphone') : nova.heard,
              maxLines: lines,
              overflow: TextOverflow.ellipsis,
              style: Type.talk.copyWith(fontSize: 18, height: 1.4, color: waiting ? Tone.textSoft : Tone.text),
            ),
          ),
          const SizedBox(height: 14),
          Row(
            children: [
              Expanded(child: SecondaryButton('Cancel', onPressed: nova.cancelListening)),
              const SizedBox(width: Gap.s),
              Expanded(child: PrimaryButton('Send now', onPressed: listening ? onDone : null)),
            ],
          ),
        ],
      ),
    );
  }
}
