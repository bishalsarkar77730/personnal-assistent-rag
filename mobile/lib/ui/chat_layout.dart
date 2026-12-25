import 'dart:math' as math;

import 'package:flutter/material.dart';

enum ChatPart { log, bar, notices, stage, desk, composer }

class ChatLayout extends StatelessWidget {
  const ChatLayout({super.key, required this.parts});

  final Map<ChatPart, Widget> parts;

  @override
  Widget build(BuildContext context) => ClipRect(
    child: CustomMultiChildLayout(
      delegate: _Stacked(),
      children: [
        for (final part in ChatPart.values)
          if (parts[part] case final child?) LayoutId(id: part, child: child),
      ],
    ),
  );
}

class _Stacked extends MultiChildLayoutDelegate {
  @override
  void performLayout(Size size) {
    var rest = size.height;
    final heights = <ChatPart, double>{};
    void take(ChatPart part, double most) {
      if (!hasChild(part)) return;
      final limit = BoxConstraints(minWidth: size.width, maxWidth: size.width, maxHeight: math.max(0, most));
      final height = layoutChild(part, limit).height;
      heights[part] = height;
      rest = math.max(0, rest - height);
    }

    take(ChatPart.composer, double.infinity);
    take(ChatPart.bar, double.infinity);
    take(ChatPart.stage, rest);
    take(ChatPart.desk, rest * 0.72);
    take(ChatPart.notices, rest * 0.72);
    layoutChild(ChatPart.log, BoxConstraints.tight(Size(size.width, rest)));

    var top = 0.0;
    for (final part in const [ChatPart.bar, ChatPart.notices, ChatPart.stage, ChatPart.log, ChatPart.desk, ChatPart.composer]) {
      if (!hasChild(part)) continue;
      positionChild(part, Offset(0, top));
      top += part == ChatPart.log ? rest : heights[part]!;
    }
  }

  @override
  bool shouldRelayout(_Stacked old) => false;
}
