import 'dart:async';

import 'package:flutter/material.dart';

import '../core/conversation.dart';
import '../core/models.dart';
import '../state/nova.dart';
import 'dates.dart';
import 'file_rows.dart';
import 'look.dart';
import 'parts.dart';
import 'prose.dart';

const _sources = {'local': 'Answered on the PC', 'cloud': 'From Gemini', 'web': 'From the web', 'device': 'Done on the PC'};

class MessageView extends StatelessWidget {
  const MessageView({super.key, required this.message, required this.nova});

  final ChatMessage message;
  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final at = message.at;
    final time = at == null ? null : clock(context, at);
    if (message.fromUser) return UserBubble(text: message.text, note: time);
    if (message.isEmpty) return const SizedBox.shrink();
    final meta = message.streaming ? '' : [?time, ?_sources[message.source]].join('  ·  ');
    return Padding(
      padding: const EdgeInsets.only(top: 20),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const NovaMark(size: 24),
          const SizedBox(width: Gap.m),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (message.text.trim().isNotEmpty) Prose(message.text, streaming: message.streaming, onLink: (url) => unawaited(nova.openLink(url))),
                if (!message.streaming && message.files.isNotEmpty) FileRows(files: message.files, nova: nova),
                if (meta.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.only(top: 6),
                    child: Text(meta, style: Type.meta),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class UserBubble extends StatelessWidget {
  const UserBubble({super.key, required this.text, this.note, this.trouble = false, this.actions = const []});

  final String text;
  final String? note;
  final bool trouble;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final under = note;
    return Padding(
      padding: const EdgeInsets.only(top: 20),
      child: LayoutBuilder(
        builder: (context, size) => Column(
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            MergeSemantics(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.end,
                children: [
                  ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: size.maxWidth * 0.82),
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        color: Tone.hover,
                        borderRadius: Round.bubble,
                        border: Border.all(color: trouble ? Tone.danger.withValues(alpha: 0.55) : Tone.line),
                      ),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 9),
                        child: Text(text, semanticsLabel: 'You: $text', style: Type.talk.copyWith(height: 1.45)),
                      ),
                    ),
                  ),
                  if (under != null)
                    Padding(
                      padding: const EdgeInsets.only(top: Gap.xs, right: 2),
                      child: Text(
                        under,
                        textAlign: TextAlign.end,
                        style: trouble ? Type.meta.copyWith(color: Tone.danger) : Type.meta,
                      ),
                    ),
                ],
              ),
            ),
            if (actions.isNotEmpty) Wrap(alignment: WrapAlignment.end, children: actions),
          ],
        ),
      ),
    );
  }
}

class OwnLineView extends StatelessWidget {
  const OwnLineView({super.key, required this.line, required this.nova});

  final OwnLine line;
  final Nova nova;

  @override
  Widget build(BuildContext context) => switch (line.delivery) {
    Delivery.sending => UserBubble(text: line.text, note: 'Sending'),
    Delivery.notSent => UserBubble(text: line.text, note: 'Not sent', trouble: true, actions: _actions),
    Delivery.unconfirmed => UserBubble(
      text: line.text,
      note: 'The PC did not confirm this. Check before sending it again.',
      trouble: true,
      actions: _actions,
    ),
  };

  List<Widget> get _actions => [
    TextAction('Remove', semantics: 'Remove: ${line.text}', color: Tone.textSoft, onPressed: () => nova.dropLine(line)),
    TextAction('Send again', semantics: 'Send again: ${line.text}', onPressed: () => nova.sayAgain(line)),
  ];
}
