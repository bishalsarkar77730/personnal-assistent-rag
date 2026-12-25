const LOCALE = "en-IN";
const clockFormat = new Intl.DateTimeFormat(LOCALE, { hour: "numeric", minute: "2-digit" });
const dayFormat = new Intl.DateTimeFormat(LOCALE, { weekday: "long", day: "numeric", month: "long" });
const dateFormat = new Intl.DateTimeFormat(LOCALE, { day: "numeric", month: "long" });
const fileDateFormat = new Intl.DateTimeFormat(LOCALE, { day: "numeric", month: "short", year: "numeric" });
const numberFormat = new Intl.NumberFormat(LOCALE);

const dayKey = (ms) => new Date(ms).toDateString();

export const clock = (ms) => clockFormat.format(ms);
export const day = (ms) => dayFormat.format(ms);
export const sameDay = (a, b) => dayKey(a) === dayKey(b);
export const count = (value) => numberFormat.format(value);
export const plural = (value, one, many) => `${count(value)} ${value === 1 ? one : many}`;
export const percent = (value) => `${Math.round(value)}%`;

export function relativeDay(ms, now = Date.now()) {
  if (sameDay(ms, now)) return "today";
  const shifted = new Date(now);
  shifted.setDate(shifted.getDate() - 1);
  if (sameDay(ms, shifted)) return "yesterday";
  return null;
}

export function dayHeading(ms) {
  const near = relativeDay(ms);
  if (near) return `${near[0].toUpperCase()}${near.slice(1)}, ${dateFormat.format(ms)}`;
  return day(ms);
}

export const fileDate = (ms) => relativeDay(ms) ?? fileDateFormat.format(ms);

export function lastSeen(ms) {
  const near = relativeDay(ms);
  return near ? `${near}, ${clock(ms)}` : fileDateFormat.format(ms);
}

export function size(bytes) {
  if (bytes < 1000) return `${bytes} bytes`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1000;
  let unit = 0;
  while (value >= 999.5 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value < 10 && unit > 0 ? value.toFixed(1) : Math.round(value)}\u00a0${units[unit]}`;
}

export function timeLeft(ms) {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  if (hours >= 48) return `${Math.floor(hours / 24)} days`;
  if (hours >= 1) return minutes ? `${hours} h ${minutes} min` : `${hours} h`;
  return `${minutes}:${String(total % 60).padStart(2, "0")}`;
}
