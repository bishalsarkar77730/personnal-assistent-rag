import 'package:flutter_test/flutter_test.dart';
import 'package:nova/core/markdown.dart';

void main() {
  test('splits blocks', () {
    final blocks = readBlocks('# Title\npara one\nstill\n\n- a\n  more\n  - b\n2. c\n\n> q\n> r\n---\n```py\nx = 1\n\ny\n```\n| a | b |\n|---|---|');
    expect(blocks.map((block) => block.kind), [
      BlockKind.heading,
      BlockKind.paragraph,
      BlockKind.item,
      BlockKind.item,
      BlockKind.item,
      BlockKind.quote,
      BlockKind.rule,
      BlockKind.code,
      BlockKind.code,
    ]);
    expect(blocks[1].text, 'para one\nstill');
    expect(blocks[2].text, 'a\nmore');
    expect(blocks[3].depth, 1);
    expect(blocks[4].marker, '2.');
    expect(blocks[5].text, 'q\nr');
    expect(blocks[7].text, 'x = 1\n\ny');
  });

  test('reads inline marks', () {
    final pieces = readPieces('a **b _c_** `d*e` [f](https://x.in/y) javascript [g](javascript:1) snake_case_name');
    expect(pieces.map((piece) => piece.text).join(), 'a b c d*e f javascript [g](javascript:1) snake_case_name');
    expect(pieces.firstWhere((piece) => piece.text == 'd*e').code, isTrue);
    expect(pieces.firstWhere((piece) => piece.text == 'f').link, 'https://x.in/y');
    expect(pieces.where((piece) => piece.link != null), hasLength(1));
  });

  test('bare links lose trailing punctuation', () {
    final pieces = readPieces('dekho https://x.in/a_(b). Bas');
    expect(pieces[1].text, 'https://x.in/a_(b)');
    expect(pieces[2].text, '. Bas');
  });

  test('hides half-written marks while streaming', () {
    expect(readBlocks('yeh **bold', streaming: true).single.text, 'yeh **bold**');
    expect(readBlocks('yeh **', streaming: true).single.text.trim(), 'yeh');
    expect(readBlocks('yeh `co', streaming: true).single.text, 'yeh `co`');
  });

  test('prepares text for the voice', () {
    expect(spokenText('**Haan**, dekho https://x.in\n```\ncode\n```\n- ek'), 'Haan, dekho link\nek');
    expect(languageOf('नमस्ते bhai कैसे हो'), 'hi-IN');
    expect(languageOf('मैंने Google Chrome खोल दिया'), 'hi-IN');
    expect(languageOf('I opened the folder named गाने for you just now'), 'en-IN');
    expect(languageOf('Aaj garmi hai'), 'en-IN');
  });
}
