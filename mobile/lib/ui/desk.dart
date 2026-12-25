import 'package:flutter/material.dart';

import '../core/models.dart';
import '../state/nova.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

class Desk extends StatelessWidget {
  const Desk({super.key, required this.nova, required this.padding});

  final Nova nova;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    final task = nova.talk.task;
    final question = nova.talk.question;
    if (task == null && question == null) return const SizedBox.shrink();
    return SingleChildScrollView(
      padding: padding,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (task != null)
            Padding(
              padding: const EdgeInsets.only(bottom: Gap.s),
              child: _TaskPanel(task: task, onStop: nova.stop),
            ),
          if (question != null)
            Padding(
              padding: const EdgeInsets.only(bottom: Gap.s),
              child: _Question(question: question, waiting: nova.answering, onAnswer: nova.answer),
            ),
        ],
      ),
    );
  }
}

class _Question extends StatelessWidget {
  const _Question({required this.question, required this.waiting, required this.onAnswer});

  final String question;
  final bool waiting;
  final void Function(bool yes) onAnswer;

  @override
  Widget build(BuildContext context) => Raised(
    strong: true,
    padding: const EdgeInsets.all(14),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Semantics(
          liveRegion: true,
          container: true,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Text('Nova needs your answer', style: Type.meta),
              const SizedBox(height: Gap.xs),
              Text(question, style: Type.talk.copyWith(fontWeight: FontWeight.w500, height: 1.45)),
            ],
          ),
        ),
        const SizedBox(height: 14),
        Row(
          children: [
            Expanded(child: SecondaryButton('No', onPressed: waiting ? null : () => onAnswer(false))),
            const SizedBox(width: Gap.s),
            Expanded(child: PrimaryButton('Yes, do it', onPressed: waiting ? null : () => onAnswer(true))),
          ],
        ),
      ],
    ),
  );
}

class _TaskPanel extends StatelessWidget {
  const _TaskPanel({required this.task, required this.onStop});

  final ScreenTask task;
  final VoidCallback onStop;

  String get _doing => switch (task.status) {
    ControlStatus.looking => 'Looking at the screen',
    ControlStatus.acting => task.guide ? 'Showing you where' : 'Working on the screen',
    ControlStatus.asking => 'Needs your answer',
    ControlStatus.paused => 'Paused',
    ControlStatus.done => 'Finished',
    ControlStatus.failed => 'Stopped',
  };

  Color get _color => switch (task.status) {
    ControlStatus.looking || ControlStatus.acting => Tone.live,
    ControlStatus.asking || ControlStatus.paused => Tone.amber,
    ControlStatus.done => Tone.success,
    ControlStatus.failed => Tone.danger,
  };

  @override
  Widget build(BuildContext context) => Raised(
    ticks: true,
    padding: const EdgeInsets.all(14),
    child: Row(
      children: [
        Expanded(
          child: Semantics(
            liveRegion: true,
            container: true,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    LiveDot(color: _color),
                    const SizedBox(width: Gap.s),
                    Expanded(child: Text(_doing, style: Type.meta)),
                  ],
                ),
                if (task.step.isNotEmpty) ...[const SizedBox(height: Gap.xs), Text(task.step, style: Type.label.copyWith(fontSize: 16))],
                if (task.task.isNotEmpty) Text(task.task, maxLines: 2, overflow: TextOverflow.ellipsis, style: Type.meta),
              ],
            ),
          ),
        ),
        if (task.status.running) ...[
          const SizedBox(width: Gap.m),
          SecondaryButton('Stop', glyph: Glyph.stop, semantics: 'Stop the screen task', onPressed: onStop),
        ],
      ],
    ),
  );
}
