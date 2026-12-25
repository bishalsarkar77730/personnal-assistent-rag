import 'package:flutter/material.dart';

const _months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const _days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];

bool sameDay(DateTime a, DateTime b) => a.year == b.year && a.month == b.month && a.day == b.day;

String dayHeading(DateTime at, DateTime now) {
  final date = '${at.day} ${_months[at.month - 1]}';
  if (sameDay(at, now)) return 'Today, $date';
  if (sameDay(at, DateTime(now.year, now.month, now.day - 1))) return 'Yesterday, $date';
  return at.year == now.year ? '${_days[at.weekday - 1]}, $date' : '$date ${at.year}';
}

String clock(BuildContext context, DateTime at) =>
    MaterialLocalizations.of(context).formatTimeOfDay(TimeOfDay.fromDateTime(at), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context));
