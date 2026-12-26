import 'dart:async';

import 'package:flutter/material.dart';

import '../core/address.dart';
import '../core/models.dart';
import '../state/nova.dart';
import '../state/words.dart';
import 'glyphs.dart';
import 'look.dart';
import 'notices.dart';
import 'parts.dart';
import 'screen_page.dart';

class PcsPage extends StatefulWidget {
  const PcsPage({super.key, required this.nova, this.onChosen, this.titled = true});

  final Nova nova;
  final VoidCallback? onChosen;
  final bool titled;

  @override
  State<PcsPage> createState() => _PcsPageState();
}

class _PcsPageState extends State<PcsPage> {
  @override
  void initState() {
    super.initState();
    widget.nova.watchPcs();
  }

  @override
  void dispose() {
    widget.nova.unwatchPcs();
    super.dispose();
  }

  void _choose(PairedPc pc) {
    widget.nova.switchTo(pc);
    widget.onChosen?.call();
  }

  void _screen(PairedPc pc) {
    final page = openScreen(context, widget.nova, before: () => widget.nova.switchTo(pc));
    unawaited(page);
  }

  @override
  Widget build(BuildContext context) {
    final nova = widget.nova;
    final farewell = nova.farewell;
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(Gap.l, Gap.xl, Gap.l, Gap.xxl),
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: Extent.page),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (widget.titled) ...[Semantics(header: true, child: const Text('My PCs', style: Type.greeting)), const SizedBox(height: Gap.l)],
              if (farewell != null) ...[NoticeCard(title: farewell.title, body: farewell.body), const SizedBox(height: Gap.l)],
              Raised(
                padding: EdgeInsets.zero,
                child: Column(
                  children: [
                    for (final (at, pc) in nova.pcs.indexed) ...[
                      if (at > 0) const Hairline(indent: Gap.l),
                      _PcRow(nova: nova, pc: pc, onChoose: () => _choose(pc), onScreen: () => _screen(pc)),
                    ],
                  ],
                ),
              ),
              const SizedBox(height: Gap.m),
              const Text('Tap a PC to give it commands, or open its screen with the button beside it.', style: Type.meta),
              const SizedBox(height: Gap.xl),
              SecondaryButton('Add a PC', glyph: Glyph.plus, onPressed: nova.addPc),
            ],
          ),
        ),
      ),
    );
  }
}

class _PcRow extends StatelessWidget {
  const _PcRow({required this.nova, required this.pc, required this.onChoose, required this.onScreen});

  final Nova nova;
  final PairedPc pc;
  final VoidCallback onChoose;
  final VoidCallback onScreen;

  @override
  Widget build(BuildContext context) {
    final current = nova.pc?.fingerprint == pc.fingerprint;
    final here = nova.presence[pc.id];
    final (words, color) = current && (nova.online || here != true)
        ? (statusWords(nova.status), nova.online ? Tone.success : Tone.amber)
        : switch (here) {
            true => ('Online', Tone.success),
            false => ('Not answering', Tone.lineStrong),
            null => ('Checking', Tone.lineStrong),
          };
    return Row(
      children: [
        Expanded(
          child: Semantics(
            selected: current,
            child: TextButton(
              onPressed: onChoose,
              style: const ButtonStyle(
                alignment: Alignment.centerLeft,
                padding: WidgetStatePropertyAll(EdgeInsets.fromLTRB(Gap.l, Gap.m, Gap.s, Gap.m)),
                shape: WidgetStatePropertyAll(RoundedRectangleBorder()),
              ),
              child: Row(
                children: [
                  GlyphView(Glyph.desktop, color: current ? Tone.accent : Tone.textSoft, size: 24),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(pc.name, maxLines: 2, overflow: TextOverflow.ellipsis, style: Type.label),
                        Row(
                          children: [
                            LiveDot(color: color, size: 6),
                            const SizedBox(width: 6),
                            Flexible(child: Text(words, style: Type.meta)),
                          ],
                        ),
                        Text('${Address(pc.host, pc.port)}', style: Type.data.copyWith(color: Tone.textSoft)),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
        IconAction(Glyph.screen, label: 'Open the screen of ${pc.name}', color: Tone.text, onPressed: onScreen),
        const SizedBox(width: Gap.xs),
      ],
    );
  }
}
