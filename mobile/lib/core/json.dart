typedef Json = Map<String, Object?>;

Json? asJson(Object? value) => value is Map ? value.map((key, item) => MapEntry('$key', item)) : null;

String asText(Object? value, [String otherwise = '']) => value is String ? value : otherwise;

String? asTextOrNull(Object? value) => value is String && value.trim().isNotEmpty ? value : null;

int? asInt(Object? value) => value is num && value.isFinite ? value.round() : null;

double? asDouble(Object? value) => value is num && value.isFinite ? value.toDouble() : null;

bool asBool(Object? value) => value == true;

List<Object?> asList(Object? value) => value is List ? value : const [];

String tidyName(Object? value, String otherwise) {
  final plain = asText(value).replaceAll(RegExp(r'[\p{C}\s]+', unicode: true), ' ').trim();
  if (plain.isEmpty) return otherwise;
  return plain.length <= 60 ? plain : '${String.fromCharCodes(plain.runes.take(59))}…';
}
