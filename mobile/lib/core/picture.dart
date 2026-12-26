import 'dart:typed_data';
import 'dart:ui';

class Piece {
  const Piece(this.at, this.jpeg);

  final Rect at;
  final Uint8List jpeg;
}

class Picture {
  const Picture({required this.number, required this.width, required this.height, required this.pieces, this.cursor});

  static Picture? read(Uint8List bytes) {
    if (bytes.length < 16 || bytes[0] != 1) return null;
    final data = ByteData.sublistView(bytes);
    final count = data.getUint16(14);
    final pieces = <Piece>[];
    var at = 16;
    for (var i = 0; i < count; i++) {
      if (at + 12 > bytes.length) return null;
      final size = data.getUint32(at + 8);
      final from = at + 12;
      if (size > bytes.length - from) return null;
      final place = Rect.fromLTWH(
        data.getUint16(at).toDouble(),
        data.getUint16(at + 2).toDouble(),
        data.getUint16(at + 4).toDouble(),
        data.getUint16(at + 6).toDouble(),
      );
      pieces.add(Piece(place, Uint8List.sublistView(bytes, from, from + size)));
      at = from + size;
    }
    return Picture(
      number: data.getUint32(2),
      width: data.getUint16(6),
      height: data.getUint16(8),
      cursor: bytes[1] == 1 ? Offset(data.getInt16(10).toDouble(), data.getInt16(12).toDouble()) : null,
      pieces: pieces,
    );
  }

  final int number;
  final int width;
  final int height;
  final Offset? cursor;
  final List<Piece> pieces;
}
