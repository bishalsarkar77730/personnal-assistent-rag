import 'package:flutter/material.dart';

import '../core/models.dart';
import '../state/nova.dart';
import 'glyphs.dart';
import 'look.dart';
import 'parts.dart';

class FileRows extends StatelessWidget {
  const FileRows({super.key, required this.files, required this.nova});

  final List<FileItem> files;
  final Nova nova;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: Gap.m),
    child: Raised(
      padding: EdgeInsets.zero,
      child: Column(
        children: [
          for (final (at, file) in files.indexed) ...[if (at > 0) const Hairline(indent: 44), _FileRow(file: file, nova: nova)],
        ],
      ),
    ),
  );
}

class _FileRow extends StatelessWidget {
  const _FileRow({required this.file, required this.nova});

  final FileItem file;
  final Nova nova;

  @override
  Widget build(BuildContext context) {
    final can = file.canOpen && nova.online;
    final note = file.canOpen ? file.folder ?? 'On the PC' : 'Nova does not open programs or scripts';
    final open = can ? () => nova.openFile(file) : null;
    return Semantics(
      label: '${file.name}. ${file.canOpen ? 'Opens on the PC' : note}',
      button: file.canOpen,
      enabled: can,
      excludeSemantics: true,
      onTap: open,
      child: TextButton(
        onPressed: open,
        style: const ButtonStyle(
          padding: WidgetStatePropertyAll(EdgeInsets.fromLTRB(Gap.m, 10, Gap.m, 10)),
          shape: WidgetStatePropertyAll(RoundedRectangleBorder()),
        ),
        child: Row(
          children: [
            GlyphView(Glyph.file, color: file.canOpen ? Tone.textSoft : Tone.lineStrong),
            const SizedBox(width: Gap.m),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(file.name, style: Type.label.copyWith(color: file.canOpen ? Tone.text : Tone.textSoft)),
                  Text(note, style: Type.meta),
                ],
              ),
            ),
            if (file.canOpen)
              Padding(
                padding: const EdgeInsets.only(left: Gap.m),
                child: Text('Open', style: Type.label.copyWith(fontSize: 14, color: can ? Tone.accent : Tone.textSoft)),
              ),
          ],
        ),
      ),
    );
  }
}
