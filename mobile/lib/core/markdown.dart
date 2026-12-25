enum BlockKind { paragraph, heading, quote, item, code, rule }

class Block {
  const Block(this.kind, this.text, {this.depth = 0, this.marker = ''});

  final BlockKind kind;
  final String text;
  final int depth;
  final String marker;
}

class Piece {
  const Piece(this.text, {this.strong = false, this.em = false, this.code = false, this.link});

  final String text;
  final bool strong;
  final bool em;
  final bool code;
  final String? link;
}

final _fence = RegExp(r'^\s*(`{3,}|~{3,})\s*[\w+#.-]*\s*$');
final _heading = RegExp(r'^\s{0,3}#{1,6}\s+(.+?)\s*#*$');
final _item = RegExp(r'^(\s*)([-*+•]|\d{1,4}[.)])\s+(.*)$');
final _quote = RegExp(r'^\s{0,3}>\s?');
final _table = RegExp(r'^\s*\|.*\|\s*$');
final _rule = RegExp(r'^\s{0,3}(?:-{3,}|\*{3,}|_{3,})\s*$');
final _inline = RegExp(
  r'(`+)([^`][\s\S]*?)\1(?!`)'
  r'|\[([^\]\n]+)\]\(((?:[^\s()]|\([^\s()]*\))+)(?:\s+"[^"\n]*")?\)'
  r"|(https?://[^\s<>\x22'`*]+)"
  r'|\*\*([^\s*][\s\S]*?)\*\*'
  r'|(?<![\p{L}\p{N}_])__([^\s_][\s\S]*?)__(?![\p{L}\p{N}_])'
  r'|(?<![\p{L}\p{N}*])\*([^\s*](?:[^*\n]*[^\s*])?)\*(?![\p{L}\p{N}*])'
  r'|(?<![\p{L}\p{N}_])_([^\s_](?:[^_\n]*[^\s_])?)_(?![\p{L}\p{N}_])',
  unicode: true,
);

String? safeLink(String target) {
  final uri = Uri.tryParse(target);
  if (uri == null || uri.host.isEmpty || uri.userInfo.isNotEmpty) return null;
  return uri.isScheme('https') || uri.isScheme('http') ? uri.toString() : null;
}

List<Block> readBlocks(String text, {bool streaming = false}) {
  final lines = text.replaceAll('\r\n', '\n').replaceAll('\r', '\n').split('\n');
  final blocks = <Block>[];
  var open = <String>[];

  void close() {
    if (open.isNotEmpty) blocks.add(Block(BlockKind.paragraph, open.join('\n')));
    open = [];
  }

  var at = 0;
  while (at < lines.length) {
    final line = lines[at];
    final fence = _fence.firstMatch(line);
    if (fence != null) {
      close();
      final body = <String>[];
      at++;
      while (at < lines.length && !(lines[at].trim().startsWith(fence[1]!) && _fence.hasMatch(lines[at]))) {
        body.add(lines[at++]);
      }
      at++;
      blocks.add(Block(BlockKind.code, body.join('\n')));
      continue;
    }
    if (_table.hasMatch(line)) {
      close();
      final rows = <String>[];
      while (at < lines.length && _table.hasMatch(lines[at])) {
        rows.add(lines[at++].trim());
      }
      blocks.add(Block(BlockKind.code, rows.join('\n')));
      continue;
    }
    at++;
    if (line.trim().isEmpty) {
      close();
    } else if (_rule.hasMatch(line)) {
      close();
      blocks.add(const Block(BlockKind.rule, ''));
    } else if (_heading.firstMatch(line) case final match?) {
      close();
      blocks.add(Block(BlockKind.heading, match[1]!));
    } else if (_quote.hasMatch(line)) {
      close();
      final rest = line.replaceFirst(_quote, '');
      final last = blocks.lastOrNull;
      if (last?.kind == BlockKind.quote && at >= 2 && _quote.hasMatch(lines[at - 2])) {
        blocks[blocks.length - 1] = Block(BlockKind.quote, '${last!.text}\n$rest');
      } else {
        blocks.add(Block(BlockKind.quote, rest));
      }
    } else if (_item.firstMatch(line) case final match?) {
      close();
      final mark = match[2]!;
      final numbered = int.tryParse(mark.substring(0, mark.length - 1)) != null;
      blocks.add(
        Block(BlockKind.item, match[3]!, depth: (match[1]!.replaceAll('\t', '    ').length ~/ 2).clamp(0, 3), marker: numbered ? mark : '•'),
      );
    } else if (open.isEmpty &&
        blocks.lastOrNull?.kind == BlockKind.item &&
        line.startsWith(RegExp(r'\s')) &&
        at >= 2 &&
        lines[at - 2].trim().isNotEmpty) {
      final last = blocks.last;
      blocks[blocks.length - 1] = Block(BlockKind.item, '${last.text}\n${line.trim()}', depth: last.depth, marker: last.marker);
    } else {
      open.add(line);
    }
  }
  close();

  final last = blocks.lastOrNull;
  if (streaming && last != null && last.kind != BlockKind.code) {
    blocks[blocks.length - 1] = Block(last.kind, _settle(last.text), depth: last.depth, marker: last.marker);
  }
  return blocks;
}

String _settle(String text) {
  final settled = text.replaceFirstMapped(RegExp(r'(^|[^*])\*$'), (match) => match[1]!);
  final outsideCode = settled.replaceAll(RegExp(r'`[^`]*`'), '');
  if ('`'.allMatches(outsideCode).length.isOdd) return '$settled`';
  if ('**'.allMatches(outsideCode).length.isOdd) {
    final trimmed = settled.trimRight();
    return trimmed.endsWith('**') ? trimmed.substring(0, trimmed.length - 2) : '$trimmed**';
  }
  return settled;
}

List<Piece> readPieces(String text, {bool strong = false, bool em = false, String? link, int depth = 0}) {
  Piece plain(String part) => Piece(part, strong: strong, em: em, link: link);
  if (depth > 4) return [plain(text)];
  final pieces = <Piece>[];
  var at = 0;
  for (final match in _inline.allMatches(text)) {
    if (match.start < at) continue;
    var end = match.end;
    List<Piece>? found;
    if (match[2] != null) {
      found = [Piece(match[2]!, code: true, strong: strong, em: em, link: link)];
    } else if (match[3] != null) {
      final target = safeLink(match[4]!);
      if (target != null) found = readPieces(match[3]!, strong: strong, em: em, link: target, depth: 5);
    } else if (match[5] != null) {
      final url = _trimUrl(match[5]!);
      final target = safeLink(url);
      if (target != null) {
        found = [Piece(url, strong: strong, em: em, link: link ?? target)];
        end = match.start + url.length;
      }
    } else if ((match[6] ?? match[7]) case final inner?) {
      found = readPieces(inner, strong: true, em: em, link: link, depth: depth + 1);
    } else if ((match[8] ?? match[9]) case final inner?) {
      found = readPieces(inner, strong: strong, em: true, link: link, depth: depth + 1);
    }
    if (found == null) continue;
    if (match.start > at) pieces.add(plain(text.substring(at, match.start)));
    pieces.addAll(found);
    at = end;
  }
  if (at < text.length) pieces.add(plain(text.substring(at)));
  return pieces;
}

String _trimUrl(String raw) {
  var url = raw.replaceFirst(RegExp(r'[.,;:!?।\x27\x22\]}]+$', unicode: true), '');
  while (url.endsWith(')') && ')'.allMatches(url).length > '('.allMatches(url).length) {
    url = url.substring(0, url.length - 1);
  }
  return url;
}

String spokenText(String text) => [
  for (final block in readBlocks(text))
    if (block.kind != BlockKind.code && block.kind != BlockKind.rule)
      readPieces(block.text).map((piece) => piece.link != null && piece.text.startsWith('http') ? 'link' : piece.text).join(),
].join('\n').trim();

String languageOf(String text) {
  final devanagari = RegExp(r'[\u0900-\u097F]').allMatches(text).length;
  final latin = RegExp(r'[A-Za-z]').allMatches(text).length;
  return devanagari > 0 && devanagari * 3 >= latin ? 'hi-IN' : 'en-IN';
}
