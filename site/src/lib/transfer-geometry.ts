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

// The tilted spine is y + .32x = pivot. A sheet's movement is proportional
// to its distance from that line, so the bound edge never slides.
export const grain = .32;
export const sheets = [
  { selector: '.paper', row: 101, pivot: 476, dx: -.04, dy: -.035 },
  { selector: '.face', row: 151, pivot: 480, dx: -.071, dy: -.064 },
  { selector: '.flap', row: 214, pivot: 502.2, dx: .19, dy: .10 },
];
const knots = [
  { row: 59, x: 0, y: 0 },
  ...sheets.map(({ row, pivot, dx, dy }) => {
    const lift = pivot - row - grain * section;
    return { row, x: lift * dx, y: lift * dy };
  }),
  { row: 386, x: 0, y: 0 },
];

// Interpolate between sheet edges at the same section (x=365) used by
// the SVG generator. The paper exposed under the lip fans into the stream.
export function displacement(row: number) {
  for (let i = 1; i < knots.length; i++) {
    const a = knots[i - 1]!;
    const b = knots[i]!;
    if (row > b.row) continue;
    const t = Math.max(0, (row - a.row) / (b.row - a.row));
    return { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
  }
  return { x: 0, y: 0 };
}

// Fold around the untouched end of each strand. The highlights and the
// printed ink share this exact shear so the two never pull apart.
export function bend(row: number) {
  const { x, edge, pitch } = root(row);
  const shift = displacement(row);
  const lift = shift.y + shift.x * pitch;
  const shear = (lift + .04 * (2 * edge - 500)) / (2 * x - 1800);
  return { shear, local: .04 * (500 - edge) - (1800 - x) * shear, remote: .04 * edge - x * shear };
}
