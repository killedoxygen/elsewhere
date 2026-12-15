import { root } from './transfer-geometry';
import { bands, gradients } from './transfer-ink';
import { optimize } from 'svgo';

type Point = [number, number];
type Curve = [Point, Point, Point, Point];

function random(seed: number) {
  return (range = 1) => {
    seed = (seed * 16807) % 2147483647;
    return (seed / 2147483647) * range;
  };
}

type Sample = ReturnType<typeof random>;

const round = (x: number) => +x.toFixed(1);
const xy = ([x, y]: Point) => `${round(x)} ${round(y)}`;

// Shorten the generated coordinates at build time. Keep every curve, ID,
// animation hook and stroke intact, including the thin tips of the tears.
function compact(svg: string) {
  return optimize(svg, {
    plugins: [{
      name: 'convertPathData',
      params: {
        makeArcs: { threshold: 0, tolerance: 0 },
        straightCurves: false,
        convertToQ: false,
        curveSmoothShorthands: false,
      },
    }],
  }).data;
}

// Main splits as [height, reach, width] in drawing units. Leave the ruled
// lines and the changes of material legible between clusters of tears.
const splits: ReadonlyArray<[number, number, number]> = [
  [67, 45, 2], [77, 78, 3], [81, 49, 1.9], [97, 29, 1.1],
  [112, 38, 1.9], [127, 87, 4.2], [141, 58, 1.9],
  [165, 57, 1.2], [175, 52, 1.9], [193, 95, 3.8], [199, 44, 2.2], [211, 37, 1.8],
  [225, 22, 1], [235, 61, 3.7], [242, 80, 2], [255, 31, 2], [261, 59, 1.9],
  [274, 55, 2], [286, 67, 3.5], [290, 48, 1.5], [304, 45, 1.8],
  [316, 84, 1.4], [322, 43, 2.6], [334, 52, 2.5], [347, 67, 1.8],
  [366, 91, 2.9], [388, 77, 1.6], [392, 50, 3.4], [403, 38, 1],
];

// Trace both sides from the open edge to a common tip. Small steps back
// along the grain leave thin barbs attached to the sides of each rip.
function split(y: number, depth: number, width: number, sample: Sample) {
  const { x, edge, pitch } = root(y);
  const slope = pitch + sample(0.048) - 0.024;
  const mark = (distance: number, gap: number) =>
    xy([x - distance, edge + slope * distance + gap * width]);

  function side(sign: number) {
    const points = [mark(-42, sign * 0.05)];
    const taper = 0.355 + sample(0.84);
    for (let t = 0; t < 0.96; t += 0.033 + sample(0.11)) {
      const radius = sign * 0.6 * (1 - t) ** taper;
      const bend = t * (1 - t) * Math.cos(10 * t + y) * 0.7;
      points.push(mark(depth * t, radius * (0.4 + sample()) + bend));
      if (sample() < 0.64) points.push(mark(depth * (t - sample(0.23)), radius * 0.54));
    }
    return points;
  }
  return `M${side(-1).join(' ')} ${mark(depth, 0)} ${side(1).reverse().join(' ')}Z`;
}

export function tornEdge() {
  const sample = random(5);
  const clusters: { row: number; path: string }[] = [];
  for (const [y, reach, width] of splits) {
    const cuts: string[] = [];
    cuts.push(split(y, reach * 0.79, width * 1.29, sample));
    if (sample() < 0.58) {
      cuts.push(split(y - 1 - sample(6), reach * (0.36 + sample(0.42)), width * 0.23, sample));
    }
    cuts.push(split(y + 1 + sample(5), reach * (0.52 + sample(0.45)), width * 0.23, sample));
    clusters.push({ row: y, path: cuts.join('') });
  }

  const contour: string[] = [];
  for (let y = 55; y < 417; y += 0.48 + sample(1.05)) {
    const { x, edge, pitch } = root(y);
    const depth = -27 + sample(37) + 36 * sample() ** 7;
    contour.push(xy([x - depth, edge + depth * pitch]));
  }
  const cuts = compact(clusters.map(({ row, path }) => `<path id="fw-cut-${row}" d="${path}"/>`).join(''));
  return { cuts, rows: clusters.map(c => c.row), points: `470 0 ${contour.join(' ')} 500 460 620 460 620 0` };
}

function strand(y: number, offset: number) {
  const { x, edge, pitch, t } = root(y);
  const middle = 245 + 61 * Math.sin(Math.PI * 1.72 * t - 0.28) + offset * 0.45;
  const rise = -135 * Math.cos(Math.PI * 1.65 * t + 0.45) + offset / 4;
  const spread = 75 * (0.6 - (t * 2 - 1) ** 2) + offset * 0.7;

  // Scale the second handle along the same tangent so the join has no kink.
  const join: Point = [945, middle];
  const handle = 184 + spread * 0.37;
  const left: Curve = [[x, edge], [655, y - 290 * pitch], [645 - spread, middle - rise], join];
  const right: Curve = [
    join, [945 + handle, middle + rise * handle / (300 + spread)],
    [1150, 500 - y + 285 * pitch], [1800 - x, 500 - edge],
  ];
  const path = `M${xy(left[0])}C${left.slice(1).map(xy).join(' ')} ${right.slice(1).map(xy).join(' ')}`;
  return { left, right, path, pitch };
}


function point([a, b, c, d]: Curve, t: number): Point {
  const s = 1 - t;
  const axis = (i: 0 | 1) => s ** 3 * a[i] + 3 * s * s * t * b[i] + 3 * s * t * t * c[i] + t ** 3 * d[i];
  return [axis(0), axis(1)];
}

// Fit a tapered fragment to the curve. At the ends, extend a point
// back into the sheet so there is no square cap at the join.
function splinter(curve: Curve, start: number, length: number, width: number, pitch = 0) {
  const [x, y] = point(curve, start);
  const tip = point(curve, start + length);
  const mid = point(curve, start + length / 2);
  const cx = 2 * mid[0] - (x + tip[0]) / 2;
  const cy = 2 * mid[1] - (y + tip[1]) / 2;
  const overlap = pitch ? Math.sign(length) * 5 : 0;
  // Wind both ends alike so overlapping fragments can share one filled path.
  const signedWidth = width * Math.sign(length);
  const base = (side: number) => xy([x - overlap, y + overlap * pitch + (pitch ? side * signedWidth * 0.14 : 0)]);
  const bend = pitch ? signedWidth * 0.72 : signedWidth;
  const tail = pitch ? `L${xy([x - 8 * overlap, y + 8 * overlap * pitch])}` : '';
  return `M${base(-1)}Q${xy([cx, cy - bend])} ${xy(tip)}Q${xy([cx, cy + bend])} ${base(1)} ${tail}Z`;
}

// A strip stays broad at the sheet. Two notched tips split along its bend.
function ribbon(curve: Curve, end: 0 | 1, length: number, width: number, pitch: number) {
  const [x, y] = point(curve, end);
  const reach = 33 * Math.sign(length);
  const at = (u: number, side: number) => {
    const [px, py] = point(curve, end + length * u);
    return xy([px, py + side * width]);
  };
  const top = xy([x - reach, y + reach * pitch]);
  const fork = 0.62 + 0.18 * Math.abs(Math.sin(y * 12));
  return `M${top}L${at(0, -0.45)}Q${at(0.18, -0.46)} ${at(0.33, -0.38)}` +
    `L${at(0.52, -0.432)} ${at(0.46, -0.30)} ${at(0.65, -0.26)} ${at(0.62, -0.21)}` +
    `Q${at(0.81, -0.19)} ${at(1, -0.12)}Q${at(0.79, -0.08)} ${at(0.53, 0)}` +
    `L${at(fork, 0.05)} ${at(0.45, 0.16)} ${at(0.55, 0.21)} ${at(0.32, 0.33)}` +
    `Q${at(0.19, 0.42)} ${at(0, 0.45)}Z`;
}

// Slivers ride the two outside curves, where the flow opens up.
function offcuts() {
  const sample = random(65);
  const edges: string[] = [];
  for (const [y, lift] of [[60, -1], [408, 1]] as const) {
    const { left, right } = strand(y, 0);
    const pieces: string[] = [];
    for (const curve of [left, right]) {
      const side = curve === left ? lift : -lift;
      for (let i = 0; i < 24; i++) {
        const t = 0.14 + sample(0.73);
        const size = sample() ** 1.65;
        const height = side * (4 + sample() ** 2 * 31) * Math.sin(t * 2.7);
        const length = 0.011 + size * 0.044;
        const width = 0.37 + size * 1.14;
        const at = (u: number, v: number) => {
          const along = t + u * length;
          const [px, py] = point(curve, curve === left ? along : 1 - along);
          return xy([px, py + height + v * width * side]);
        };
        pieces.push(`M${at(0, 0)}L${at(0.48, 0.73)} ${at(0.72, 0.39)} ${at(0.58, 0.41)} ${at(1, 0)} ${at(0.32, -0.18)}Z`);
        if (size > 0.48) pieces.push(`M${at(0.35, -1.7)}L${at(0.64, -1.5)} ${at(0.83, -1.55)}Z`);
      }
    }
    edges.push(`<path data-fold="${y}" fill="url(#stream)" d="${pieces.join('')}"/>`);
  }
  return edges.join('');
}

// Each group of fibres shares a strip of paper, its colour and its bend.
function* ribbons(sample: Sample) {
  for (const [top, bottom, ink] of bands) {
    for (let row = top; row < bottom;) {
      const size = Math.min(bottom - row, 3.45 + sample() ** 1.5 * 14);
      const offset = (sample() - 0.5) * 42;
      const length = 0.135 + sample() ** 1.12 * 0.345;
      yield { row, size, offset, length, ink };
      row += size;
    }
  }
}

// Neighbouring fibres share a pivot on the heavy sheets. The exposed page
// stretches in two directions, so leave those fibres free to move individually.
function sheetPivot(row: number) {
  if (row < 81) return 70;
  if (row < 115) return 99;
  if (row < 152) return 136;
  if (row < 250) return 225;
  if (row < 315) return 285;
  return 365;
}

/** The moving ink reads the same paths as the print in the 1800 by 500 viewBox. */
export function transfer() {
  const sample = random(29);
  const parts: string[] = [];
  let previousFold = 0;
  let i = 0;
  for (const { row, size, offset, length, ink } of ribbons(sample)) {
    const peel = strand(row + size / 2, offset);
    const fan = ink === 'face';
    const center = round(row + size / 2);
    const fold = fan ? 0 : sheetPivot(center);
    if (previousFold !== fold) {
      if (previousFold) parts.push('</g>');
      if (fold) parts.push(`<g class="sheet" data-fold="${fold}">`);
      previousFold = fold;
    }
    const ends = ribbon(peel.left, 0, length, size * 0.58, peel.pitch)
      + ribbon(peel.right, 1, -length, size * 0.58, peel.pitch);
    parts.push(`<path ${fan ? `data-fold="${center}"` : ''} fill="url(#${ink}-solid)" d="${ends}"/>`);

    const count = Math.ceil(size * 0.85);
    for (let j = 0; j < count; j++, i++) {
      const loose = i % 3 === 0;
      const y = row + size * (j + 0.5) / count;
      const { left, right, path, pitch } = strand(y, offset + (sample() - 0.5) * (loose ? 201 : 15));
      if (fan) parts.push(`<g data-fold="${round(y)}">`);
      const color = `${ink}-${sample() < 0.30 ? 'shadow' : 'solid'}`;
      const width = round(0.2 + sample() ** 2.3 * (loose ? 0.49 : 1.6));
      const breaks = loose
        ? [5 + sample(45), 3 + sample(27), 3 + sample(12), 5 + sample(70), 5 + sample(90), 2 + sample(21)]
        : [];
      const pattern = breaks.length ? ` stroke-dasharray="${breaks.map(round).join(' ')}"` : '';

      const chips = [left, right].map(curve => {
        const span = 0.048 + sample() ** 1.35 * 0.16;
        const thickness = (0.38 + sample() ** 1.6 * (loose ? 1.35 : 6.4)) * Math.min(1, span * 9);
        const along = 0.09 + sample(0.688);
        return curve === left
          ? splinter(left, along, span, thickness)
          : splinter(right, 1 - along, -span, thickness);
      });
      const pigment = i % 7 === 0 ? `${ink}-glint` : color;
      let roots = '';
      if (!loose) {
        const span = length * 0.68 + sample(0.2);
        roots = splinter(left, 0, span, 0.64, pitch) + splinter(right, 1, -span, 0.64, pitch);
      }
      // Each highlighted strip travels one full dash period per pass.
      let glint = '';
      if (i % 8 === 1) {
        const dash = Math.floor(8 + sample(56));
        const phase = Math.floor(sample(360));
        const weight = round(0.58 + sample(1.08));
        const period = 6 + i % 5;
        glint = ` data-glint="${ink} ${dash} ${phase} ${weight} ${period}"`;
      }
      parts.push(`<path d="${path}" stroke="url(#${color})" stroke-width="${width}"${pattern}${glint}/>`);
      if (pigment === color) chips.push(roots);
      parts.push(`<path fill="url(#${pigment})" d="${chips.join('')}"/>`);
      if (roots && pigment !== color) parts.push(`<path fill="url(#${color})" d="${roots}"/>`);
      if (fan) parts.push('</g>');
    }
  }
  parts.push('</g>');
  return `<defs>${gradients()}
  <linearGradient id="stream" gradientUnits="userSpaceOnUse" x1="365" x2="1435">
    <stop stop-color="#cd192e"/><stop offset=".18" stop-color="#f83046"/>
    <stop offset=".34" stop-color="#ff6862"/><stop offset=".46" stop-color="#ffb28e"/>
    <stop offset=".47" stop-color="#23080c"/><stop offset=".66" stop-color="#0b0909"/>
    <stop offset="1" stop-color="#25080e"/>
  </linearGradient></defs>
      <g fill="none" stroke-linecap="round">${compact(parts.join('') + offcuts())}</g>`;
}
