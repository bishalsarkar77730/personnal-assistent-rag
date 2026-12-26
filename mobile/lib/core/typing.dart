import 'dart:math' as math;

const typingRoom = '\u200b\u200b\u200b\u200b\u200b\u200b\u200b\u200b';

class Typed {
  const Typed(this.erased, this.added);

  final int erased;
  final String added;
}

Typed typedBetween(String before, String after) {
  final old = before.runes.toList();
  final now = after.runes.toList();
  final most = math.min(old.length, now.length);
  var same = 0;
  while (same < most && old[same] == now[same]) {
    same++;
  }
  final added = String.fromCharCodes(now.skip(same)).replaceAll('\u200b', '');
  return Typed(old.length - same, added);
}

const _named = {' ': 'space', '+': 'plus', '-': 'minus', '\n': 'enter', '\t': 'tab'};

String keyFor(String character) => _named[character] ?? character.toLowerCase();
