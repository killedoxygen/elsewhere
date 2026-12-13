// Rows are measured on a vertical section through the tilted sheets.
export const section = 365;

function pitchAt(row: number) {
  return 0.272 + 0.052 * ((row - 59) / 352) ** 3;
}

// The root follows the outline of the stacked sheets. Both the mask and
// the strands use these coordinates so a fibre leaves at the paper's angle.
export function root(y: number) {
  const t = (y - 59) / 352;
  const pitch = pitchAt(y);
  const limit = Math.min(465 + Math.max(0, y - 104) * 0.9, 566, 598 - y * 0.22);
  const x = limit - 53 + 13 * Math.sin(y / 16) + 10 * Math.cos(y / 6) + 5 * Math.sin(y / 2.7);
  return { x, edge: y - (x - section) * pitch, pitch, t };
}

// The teeth of the cut extend either side of the root. Trace each point
// back along its grain to find which row moves it when the folder opens.
export function rowAt(x: number, y: number) {
  let row = y;
  for (let i = 0; i < 3; i++) row = y + (x - section) * pitchAt(row);
  return row;
}
