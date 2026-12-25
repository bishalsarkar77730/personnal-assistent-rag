import 'package:flutter/material.dart';

import '../core/models.dart';
import '../state/nova.dart';
import 'core_view.dart';
import 'look.dart';
import 'parts.dart';

enum StageSize { closed, strip, open }

String moodWords(Nova nova) {
  if (nova.hearing != Hearing.off) {
    return switch (nova.hearing) {
      Hearing.starting => 'Starting the microphone',
      Hearing.finishing => 'One moment',
      _ => 'Listening',
    };
  }
  if (nova.voiceSpeaking) return 'Reading aloud';
  if (nova.talk.taskRunning) return 'Working on the screen';
  return switch (nova.talk.state) {
    PcState.idle => nova.talk.streaming ? 'Answering' : 'Ready',
    PcState.thinking => 'Thinking',
    PcState.searching => 'Searching the web',
    PcState.listening => 'The PC is listening',
    PcState.speaking => 'Speaking on the PC',
  };
}

class ChatStage extends StatelessWidget {
  const ChatStage({super.key, required this.nova, required this.stage, required this.openHeight, required this.side});

  final Nova nova;
  final StageSize stage;
  final double openHeight;
  final double side;

  @override
  Widget build(BuildContext context) => LayoutBuilder(builder: (context, size) => _stage(context, size.maxWidth));

  Widget _stage(BuildContext context, double width) {
    final open = stage == StageSize.open;
    final closed = stage == StageSize.closed;
    const strip = 60.0;
    final still = MediaQuery.disableAnimationsOf(context);
    final pace = still ? Duration.zero : Pace.stage;
    final height = closed ? 0.0 : (open ? openHeight : strip);
    return AnimatedContainer(
      duration: pace,
      curve: Curves.easeOutCubic,
      height: height,
      clipBehavior: Clip.hardEdge,
      decoration: BoxDecoration(
        color: open || closed ? Tone.canvas : Tone.side,
        border: Border(bottom: BorderSide(color: closed ? Colors.transparent : Tone.line)),
      ),
      child: closed && !nova.talk.loaded
          ? null
          : CustomPaint(
              painter: open ? const DotGridPainter() : null,
              child: Stack(
                clipBehavior: Clip.none,
                children: [
                  AnimatedPositioned(
                    duration: pace,
                    curve: Curves.easeOutCubic,
                    top: 0,
                    bottom: open ? 26 : 0,
                    left: open ? 0 : side - 10,
                    width: open ? width : 72,
                    child: OverflowBox(
                      minWidth: 0,
                      minHeight: 0,
                      maxWidth: double.infinity,
                      maxHeight: double.infinity,
                      child: CoreView(size: open ? openHeight * 1.08 : 88, state: nova.mood, level: nova.level),
                    ),
                  ),
                  if (!closed)
                    Align(
                      alignment: open ? Alignment.bottomCenter : Alignment.centerLeft,
                      child: Padding(
                        padding: open ? const EdgeInsets.fromLTRB(Gap.l, 0, Gap.l, 10) : EdgeInsets.only(left: side + 68, right: side),
                        child: StageLabel(nova: nova),
                      ),
                    ),
                ],
              ),
            ),
    );
  }
}

class StageLabel extends StatelessWidget {
  const StageLabel({super.key, required this.nova});

  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final active = nova.online && nova.mood != CoreState.idle;
    final words = nova.online || nova.hearing != Hearing.off ? moodWords(nova) : 'Not connected';
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        LiveDot(color: active ? Tone.live : (nova.online ? Tone.success : Tone.textSoft)),
        const SizedBox(width: Gap.s),
        Flexible(
          child: Semantics(
            liveRegion: true,
            child: AnimatedSwitcher(
              duration: Pace.quick,
              child: Text(words, key: ValueKey(words), maxLines: 1, overflow: TextOverflow.ellipsis, style: Type.label.copyWith(fontSize: 14)),
            ),
          ),
        ),
      ],
    );
  }
}
