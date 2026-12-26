import 'dart:async';

import 'package:flutter/material.dart';

import '../core/address.dart';
import '../platform/store.dart';
import '../state/nova.dart';
import '../state/words.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

const appVersion = '1.0.0';

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final pc = nova.pc;
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(Gap.l, Gap.xl, Gap.l, Gap.xxl),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: Extent.page),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (pc != null)
                _Group(
                  title: 'Your PC',
                  children: [
                    Padding(
                      padding: const EdgeInsets.fromLTRB(Gap.l, 14, Gap.l, 14),
                      child: Row(
                        children: [
                          const GlyphView(Glyph.desktop, color: Tone.textSoft, size: 24),
                          const SizedBox(width: 14),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(pc.name, style: Type.heading),
                                Text(statusWords(nova.status), style: Type.soft),
                                Text('${Address(pc.host, pc.port)}', style: Type.data.copyWith(color: Tone.textSoft)),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                    const Hairline(),
                    _Row(label: 'Forget this PC', color: Tone.danger, onTap: () => unawaited(_confirm(context, pc.name))),
                  ],
                ),
              _Group(
                title: 'Speaking',
                note:
                    'Your phone’s own speech service turns your voice into text. Depending on the phone, it may use the internet. Nova only gets the text.',
                children: [
                  for (final (at, language) in SpeechLanguage.values.indexed) ...[
                    if (at > 0) const Hairline(indent: Gap.l),
                    _Language(language: language, nova: nova),
                  ],
                ],
              ),
              _Group(
                title: 'Replies',
                children: [
                  _Toggle(
                    label: 'Read replies aloud',
                    detail: 'Answers to what you ask from this phone',
                    on: nova.readAloud,
                    onChanged: (on) => unawaited(nova.chooseReadAloud(on)),
                  ),
                ],
              ),
              const _Group(
                title: 'About',
                children: [
                  Padding(
                    padding: EdgeInsets.all(Gap.l),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        NovaMark(size: 36),
                        SizedBox(width: 14),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text('Nova for phones', style: Type.label),
                              Text('Version $appVersion', style: Type.meta),
                              SizedBox(height: Gap.s),
                              Text(
                                'What you say goes straight to your PC over your own network or Tailscale, encrypted. No account, no tracking.',
                                style: Type.soft,
                              ),
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  Future<void> _confirm(BuildContext context, String name) async {
    final sure = await showDialog<bool>(
      context: context,
      barrierColor: const Color(0xB3000000),
      builder: (context) => _ForgetDialog(name: name),
    );
    if (sure ?? false) await nova.forget();
  }
}

class _Group extends StatelessWidget {
  const _Group({required this.title, required this.children, this.note});

  final String title;
  final List<Widget> children;
  final String? note;

  @override
  Widget build(BuildContext context) {
    final under = note;
    return Padding(
      padding: const EdgeInsets.only(bottom: 28),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 2, bottom: Gap.s),
            child: Semantics(
              header: true,
              child: Text(title, style: Type.label.copyWith(fontSize: 14, color: Tone.textSoft)),
            ),
          ),
          Raised(
            padding: EdgeInsets.zero,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: children),
          ),
          if (under != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(2, Gap.s, 2, 0),
              child: Text(under, style: Type.meta),
            ),
        ],
      ),
    );
  }
}

const _rowStyle = ButtonStyle(
  alignment: Alignment.centerLeft,
  minimumSize: WidgetStatePropertyAll(Size(double.infinity, 52)),
  padding: WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: Gap.l, vertical: 10)),
  shape: WidgetStatePropertyAll(RoundedRectangleBorder()),
);

class _Row extends StatelessWidget {
  const _Row({required this.label, required this.onTap, this.color = Tone.text});

  final String label;
  final VoidCallback onTap;
  final Color color;

  @override
  Widget build(BuildContext context) => TextButton(
    onPressed: onTap,
    style: _rowStyle,
    child: Text(label, style: Type.label.copyWith(color: color)),
  );
}

class _Language extends StatelessWidget {
  const _Language({required this.language, required this.nova});

  final SpeechLanguage language;
  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final chosen = nova.language == language;
    void choose() => unawaited(nova.chooseLanguage(language));
    return Semantics(
      label: language.full,
      selected: chosen,
      inMutuallyExclusiveGroup: true,
      excludeSemantics: true,
      onTap: choose,
      child: TextButton(
        onPressed: choose,
        style: _rowStyle,
        child: Row(
          children: [
            Expanded(child: Text(language.full, style: Type.label)),
            if (chosen) const GlyphView(Glyph.done, color: Tone.accent, weight: 2),
          ],
        ),
      ),
    );
  }
}

class _Toggle extends StatelessWidget {
  const _Toggle({required this.label, required this.detail, required this.on, required this.onChanged});

  final String label;
  final String detail;
  final bool on;
  final void Function(bool on) onChanged;

  @override
  Widget build(BuildContext context) => Semantics(
    label: '$label. $detail',
    toggled: on,
    excludeSemantics: true,
    onTap: () => onChanged(!on),
    child: TextButton(
      onPressed: () => onChanged(!on),
      style: _rowStyle,
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(label, style: Type.label),
                Text(detail, style: Type.meta),
              ],
            ),
          ),
          const SizedBox(width: Gap.l),
          AnimatedContainer(
            duration: Pace.quick,
            width: 44,
            height: 26,
            padding: const EdgeInsets.all(3),
            alignment: on ? Alignment.centerRight : Alignment.centerLeft,
            decoration: BoxDecoration(
              color: on ? Tone.button : Tone.fill,
              borderRadius: const BorderRadius.all(Radius.circular(13)),
              border: Border.all(color: on ? Tone.button : Tone.textSoft),
            ),
            child: DecoratedBox(
              decoration: BoxDecoration(color: on ? Tone.onButton : Tone.textSoft, shape: BoxShape.circle),
              child: const SizedBox.square(dimension: 18),
            ),
          ),
        ],
      ),
    ),
  );
}

class _ForgetDialog extends StatelessWidget {
  const _ForgetDialog({required this.name});

  final String name;

  @override
  Widget build(BuildContext context) => Dialog(
    elevation: 0,
    backgroundColor: Tone.raised,
    insetPadding: const EdgeInsets.all(20),
    shape: const RoundedRectangleBorder(
      borderRadius: Round.composer,
      side: BorderSide(color: Tone.lineStrong),
    ),
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 420),
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(20),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Semantics(header: true, child: Text('Forget $name?', style: Type.title)),
            const SizedBox(height: Gap.s),
            const Text(
              'This phone deletes its key and can no longer control the PC. To remove the phone from the PC’s list too, do that in Nova on the PC.',
              style: Type.soft,
            ),
            const SizedBox(height: 20),
            SecondaryButton('Forget it', danger: true, onPressed: () => Navigator.pop(context, true)),
            const SizedBox(height: Gap.s),
            SecondaryButton('Cancel', onPressed: () => Navigator.pop(context, false)),
          ],
        ),
      ),
    ),
  );
}
