import 'package:flutter/material.dart';

import '../core/models.dart';
import '../state/nova.dart';
import 'dates.dart';
import 'glyphs.dart';
import 'look.dart';
import 'message_view.dart';
import 'parts.dart';

class ChatLog extends StatefulWidget {
  const ChatLog({super.key, required this.nova, required this.side});

  final Nova nova;
  final double side;

  @override
  State<ChatLog> createState() => _ChatLogState();
}

class _ChatLogState extends State<ChatLog> {
  final _scroll = ScrollController();
  final _built = <int, (ChatMessage, bool, Widget)>{};
  final _seen = <int>{};
  bool _away = false;
  bool _first = true;
  int _ownCount = 0;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(_scrolled);
    _ownCount = widget.nova.talk.own.length;
  }

  @override
  void didUpdateWidget(ChatLog old) {
    super.didUpdateWidget(old);
    final own = widget.nova.talk.own.length;
    if (own > _ownCount) WidgetsBinding.instance.addPostFrameCallback((_) => _toEnd());
    _ownCount = own;
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _scrolled() {
    final away = _scroll.hasClients && _scroll.offset > 160;
    if (away != _away) setState(() => _away = away);
  }

  void _toEnd() {
    if (_scroll.hasClients) _scroll.jumpTo(0);
  }

  Widget _message(ChatMessage message) {
    final online = widget.nova.online;
    final known = _built[message.id];
    if (known != null && identical(known.$1, message) && known.$2 == online) return known.$3;
    final fresh = _seen.add(message.id) && !_first && !message.fromUser;
    final view = RepaintBoundary(
      key: ValueKey(message.id),
      child: Arrive(
        animate: fresh,
        child: MessageView(message: message, nova: widget.nova),
      ),
    );
    _built[message.id] = (message, online, view);
    return view;
  }

  List<Widget> _entries(BuildContext context) {
    final talk = widget.nova.talk;
    final now = DateTime.now();
    final ids = {for (final message in talk.messages) message.id};
    _built.removeWhere((id, _) => !ids.contains(id));
    DateTime? day;
    final entries = [
      for (final message in talk.messages) ...[
        if (message.at case final at? when day == null || !sameDay(day, at))
          Padding(
            padding: EdgeInsets.only(top: day == null ? 0 : 28),
            child: Text(dayHeading(day = at, now), textAlign: TextAlign.center, style: Type.meta),
          ),
        _message(message),
      ],
      for (final line in talk.own)
        Arrive(
          key: ValueKey('own-${line.key}'),
          animate: true,
          child: OwnLineView(line: line, nova: widget.nova),
        ),
    ];
    _first = false;
    return entries;
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, size) => Stack(
      children: [
        SelectionArea(
          child: Scrollbar(
            controller: _scroll,
            child: SingleChildScrollView(
              controller: _scroll,
              reverse: true,
              physics: const _HoldPlace(parent: AlwaysScrollableScrollPhysics()),
              child: ConstrainedBox(
                constraints: BoxConstraints(minHeight: size.maxHeight, minWidth: size.maxWidth),
                child: Padding(
                  padding: EdgeInsets.fromLTRB(widget.side, Gap.l, widget.side, Gap.l),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: _entries(context)),
                ),
              ),
            ),
          ),
        ),
        if (_away)
          Positioned(
            right: widget.side,
            bottom: Gap.s,
            child: IconAction(
              Glyph.down,
              label: 'Go to the latest message',
              round: true,
              fill: Tone.hover,
              border: Tone.lineStrong,
              color: Tone.text,
              onPressed: _toEnd,
            ),
          ),
      ],
    ),
  );
}

class _HoldPlace extends ScrollPhysics {
  const _HoldPlace({super.parent});

  @override
  _HoldPlace applyTo(ScrollPhysics? ancestor) => _HoldPlace(parent: buildParent(ancestor));

  @override
  double adjustPositionForNewDimensions({
    required ScrollMetrics oldPosition,
    required ScrollMetrics newPosition,
    required bool isScrolling,
    required double velocity,
  }) {
    final grown = newPosition.maxScrollExtent - oldPosition.maxScrollExtent;
    final settled = oldPosition.viewportDimension == newPosition.viewportDimension;
    if (settled && grown > 0 && oldPosition.pixels > 48) return oldPosition.pixels + grown;
    return super.adjustPositionForNewDimensions(oldPosition: oldPosition, newPosition: newPosition, isScrolling: isScrolling, velocity: velocity);
  }
}
