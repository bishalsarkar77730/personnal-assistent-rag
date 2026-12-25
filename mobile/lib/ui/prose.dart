import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../core/markdown.dart';
import 'look.dart';
import 'parts.dart';

class Prose extends StatefulWidget {
  const Prose(this.text, {super.key, required this.streaming, required this.onLink});

  final String text;
  final bool streaming;
  final void Function(String url) onLink;

  @override
  State<Prose> createState() => _ProseState();
}

class _ProseState extends State<Prose> {
  final _taps = <TapGestureRecognizer>[];

  void _forget() {
    for (final tap in _taps) {
      tap.dispose();
    }
    _taps.clear();
  }

  @override
  void dispose() {
    _forget();
    super.dispose();
  }

  InlineSpan _span(Piece piece) {
    final link = piece.link;
    TapGestureRecognizer? tap;
    if (link != null) {
      tap = TapGestureRecognizer()..onTap = () => widget.onLink(link);
      _taps.add(tap);
    }
    return TextSpan(
      text: piece.text,
      recognizer: tap,
      semanticsLabel: link == null ? null : '${piece.text}, link',
      style: TextStyle(
        fontWeight: piece.strong ? FontWeight.w600 : null,
        fontStyle: piece.em ? FontStyle.italic : null,
        fontFamily: piece.code ? 'monospace' : null,
        fontSize: piece.code ? 14.5 : null,
        backgroundColor: piece.code ? Tone.fill : null,
        color: link == null ? null : Tone.accent,
        decoration: link == null ? null : TextDecoration.underline,
        decorationColor: link == null ? null : Tone.accent,
      ),
    );
  }

  Widget _text(String text, TextStyle style) => Text.rich(TextSpan(children: [for (final piece in readPieces(text)) _span(piece)]), style: style);

  Widget _block(Block block) => switch (block.kind) {
    BlockKind.paragraph => _text(block.text, Type.talk),
    BlockKind.heading => _text(block.text, Type.talk.copyWith(fontWeight: FontWeight.w600)),
    BlockKind.rule => const Hairline(),
    BlockKind.quote => DecoratedBox(
      decoration: BoxDecoration(
        border: Border(left: BorderSide(color: Tone.lineStrong)),
      ),
      child: Padding(padding: const EdgeInsets.only(left: 14), child: _text(block.text, Type.talk)),
    ),
    BlockKind.item => Padding(
      padding: EdgeInsets.only(left: 18.0 * block.depth),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ConstrainedBox(
            constraints: const BoxConstraints(minWidth: 18),
            child: Text('${block.marker} ', style: Type.talk.copyWith(color: Tone.textSoft)),
          ),
          Expanded(child: _text(block.text, Type.talk)),
        ],
      ),
    ),
    BlockKind.code => DecoratedBox(
      decoration: BoxDecoration(
        color: Tone.raised,
        borderRadius: Round.card,
        border: Border.all(color: Tone.line),
      ),
      child: SizedBox(
        width: double.infinity,
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: Gap.m),
          child: Text(block.text, style: Type.data.copyWith(color: Tone.text, fontSize: 13.5, height: 1.5)),
        ),
      ),
    ),
  };

  @override
  Widget build(BuildContext context) {
    _forget();
    final blocks = readBlocks(widget.text, streaming: widget.streaming);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final (at, block) in blocks.indexed)
          Padding(
            padding: EdgeInsets.only(top: at == 0 ? 0 : (block.kind == BlockKind.item && blocks[at - 1].kind == BlockKind.item ? 4 : 11)),
            child: _block(block),
          ),
      ],
    );
  }
}
