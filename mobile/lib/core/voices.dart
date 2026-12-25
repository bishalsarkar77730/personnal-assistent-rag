enum VoiceGender {
  male,
  female;

  static VoiceGender read(Object? value) => value == female.name ? female : male;
}

class PhoneVoice {
  const PhoneVoice({required this.name, this.offline = true, this.installed = true, this.features = const []});

  final String name;
  final bool offline;
  final bool installed;
  final List<String> features;
}

const _known = {
  'hi-in-x-hia': VoiceGender.female,
  'hi-in-x-hic': VoiceGender.female,
  'hi-in-x-hid': VoiceGender.male,
  'hi-in-x-hie': VoiceGender.male,
  'en-in-x-ena': VoiceGender.female,
  'en-in-x-enc': VoiceGender.female,
  'en-in-x-end': VoiceGender.male,
  'en-in-x-ene': VoiceGender.male,
};

final _spelled = RegExp(r'(?<![a-z])(female|male)(?![a-z])');
final _lettered = RegExp(r'smt([fm])\d');

VoiceGender? genderOf(PhoneVoice voice) {
  final name = voice.name.toLowerCase();
  for (final MapEntry(:key, :value) in _known.entries) {
    if (name.startsWith('$key-') || name == key) return value;
  }
  for (final text in [name, ...voice.features.map((feature) => feature.toLowerCase())]) {
    final word = _spelled.firstMatch(text)?.group(1);
    if (word != null) return VoiceGender.read(word);
  }
  return switch (_lettered.firstMatch(name)?.group(1)) {
    'f' => VoiceGender.female,
    'm' => VoiceGender.male,
    _ => null,
  };
}

String? chooseVoice(List<PhoneVoice> voices, VoiceGender wanted) {
  final fitting = [
    for (final voice in voices)
      if (voice.offline && voice.installed && genderOf(voice) == wanted) voice.name,
  ]..sort();
  return fitting.firstOrNull;
}
