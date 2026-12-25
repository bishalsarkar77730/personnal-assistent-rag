const PAD = 8;
const EDGE = 5;
const GAP = 12;
const SMALLEST = 20;
const PANEL = { width: 440, height: 200 };

const clamp = (value, low, high) => Math.min(Math.max(value, low), Math.max(low, high));

export function toPage(area, origin, scale, page) {
  const x = (area.x - origin.x) / scale;
  const y = (area.y - origin.y) / scale;
  const width = area.width / scale;
  const height = area.height / scale;
  if (x + width <= 0 || y + height <= 0 || x >= page.width || y >= page.height) return null;
  const padX = Math.max(PAD, (SMALLEST - width) / 2);
  const padY = Math.max(PAD, (SMALLEST - height) / 2);
  const left = clamp(x - padX, EDGE, page.width - EDGE - SMALLEST);
  const top = clamp(y - padY, EDGE, page.height - EDGE - SMALLEST);
  return {
    x: left,
    y: top,
    width: clamp(x + width + padX, left + SMALLEST, page.width - EDGE) - left,
    height: clamp(y + height + padY, top + SMALLEST, page.height - EDGE) - top,
  };
}

function overlap(a, b) {
  const wide = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
  const tall = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
  return wide > 0 && tall > 0 ? wide * tall : 0;
}

export function placeNote(box, note, page, taken) {
  const middleX = box.x + box.width / 2 - note.width / 2;
  const middleY = box.y + box.height / 2 - note.height / 2;
  const panel = { x: (page.width - PANEL.width) / 2, y: 0, ...PANEL };
  const spots = [
    [middleX, box.y + box.height + GAP],
    [middleX, box.y - GAP - note.height],
    [box.x + box.width + GAP, middleY],
    [box.x - GAP - note.width, middleY],
    [middleX, box.y + box.height - note.height - GAP],
  ].map(([x, y]) => ({
    x: Math.round(clamp(x, EDGE, page.width - note.width - EDGE)),
    y: Math.round(clamp(y, EDGE, page.height - note.height - EDGE)),
    ...note,
  }));
  const cost = (spot) => [...taken, panel].reduce((sum, other) => sum + overlap(spot, other), 0);
  return spots.reduce((best, spot) => (cost(spot) < cost(best) ? spot : best));
}
