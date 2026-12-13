import { root, rowAt, section } from '@/lib/transfer-geometry';

// The tilted spine is y + .32x = pivot. A sheet's movement is proportional
// to its distance from that line, so the bound edge never slides.
const grain = .32;
const sheets = [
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
function displacement(row: number) {
  for (let i = 1; i < knots.length; i++) {
    const a = knots[i - 1]!;
    const b = knots[i]!;
    if (row > b.row) continue;
    const t = Math.max(0, (row - a.row) / (b.row - a.row));
    return { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
  }
  return { x: 0, y: 0 };
}

function rigFolder(folder: SVGGElement) {
  const layers = sheets.map(sheet => ({
    ...sheet, part: folder.querySelector<SVGUseElement>(sheet.selector)!,
  }));
  const cuts = Array.from(folder.querySelectorAll<SVGUseElement>('[data-cut]'), part => ({
    part, shift: displacement(Number(part.dataset.cut)),
  }));
  const edge = folder.querySelector<SVGPolygonElement>('.contour')!;
  const restingEdge = edge.getAttribute('points')!;
  const points = Array.from(edge.points, ({ x, y }) => ({ x, y, shift: displacement(rowAt(x, y)) }));
  let previous = 0;

  return (open: number) => {
    if (open === previous) return;
    previous = open;
    if (!open) {
      for (const { part } of layers) part.removeAttribute('transform');
      for (const { part } of cuts) part.removeAttribute('transform');
      edge.setAttribute('points', restingEdge);
      return;
    }

    for (const { part, pivot, dx, dy } of layers) {
      const a = dx * open, b = dy * open;
      part.setAttribute('transform', `matrix(${1 - grain * a} ${-grain * b} ${-a} ${1 - b} ${pivot * a} ${pivot * b})`);
    }
    for (const { part, shift } of cuts) {
      part.setAttribute('transform', `translate(${shift.x * open} ${shift.y * open})`);
    }
    edge.setAttribute('points', points.map(({ x, y, shift }) =>
      `${(x + shift.x * open).toFixed(2)},${(y + shift.y * open).toFixed(2)}`
    ).join(' '));
  };
}

function rig(print: HTMLElement) {
  const local = rigFolder(print.querySelector<SVGGElement>('[data-folder="local"]')!);
  const remote = rigFolder(print.querySelector<SVGGElement>('[data-folder="remote"]')!);
  const tension = .04;
  const ribbons = Array.from(print.querySelectorAll<SVGElement>('[data-fold]'), element => {
    const row = Number(element.dataset.fold);
    const { x, edge, pitch } = root(row);
    const shift = displacement(row);
    // Project the paper's movement along its grain to keep the colour
    // change on the seam. The other root is rotated about (900, 250).
    const lift = shift.y + shift.x * pitch;
    const shear = (lift + tension * (2 * edge - 500)) / (2 * x - 1800);
    return { element, x, edge, shear };
  });

  return (open: number) => {
    local(Math.max(0, open));
    remote(Math.max(0, -open));
    for (const { element, x, edge, shear } of ribbons) {
      if (!open) {
        element.removeAttribute('transform');
        continue;
      }
      // Pivot the stream about the closed folder, including its highlights.
      const fixedX = open > 0 ? 1800 - x : x;
      const fixedY = open > 0 ? 500 - edge : edge;
      const b = shear * Math.abs(open), t = tension * Math.abs(open);
      element.setAttribute('transform', `matrix(1 ${b} 0 ${1 - t} 0 ${fixedY * t - fixedX * b})`);
    }
  };
}

export function animateTransfer(print: HTMLElement): void {
  const flow = print.querySelector<SVGSVGElement>('.flow')!;
  const enabled = matchMedia('(hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)');
  let fold: ReturnType<typeof rig> | undefined;
  let progress = 0;
  let direction = 0;
  let previous = 0;
  let speed = 0;
  let distance = 0;
  let frame = 0;

  function advance(now: number): void {
    const dt = Math.min(50, Math.max(0, now - previous));
    previous = now;
    // A single signed position passes through closed when switching sides.
    const switching = progress * direction < 0;
    const step = dt / (switching ? 360 : direction ? 760 : 820);
    const next = progress + Math.max(-step, Math.min(step, direction - progress));
    if (progress !== next) {
      progress = next;
      const amount = Math.abs(progress);
      const open = amount * amount * (3 - 2 * amount);
      fold?.(Math.sign(progress) * open);
      flow.style.setProperty('--pressure', (1 + open * .22).toFixed(2));
    }

    // Add to the idle motion (~45 units/s), preserving each highlight's phase.
    const target = direction ? direction * 112 - 45 : 0;
    speed += (target - speed) * (1 - Math.exp(-dt / 320));
    distance = (distance + speed * dt / 1000) % 360;
    flow.style.setProperty('--travel', `${distance.toFixed(2)}px`);
    frame = direction || progress || Math.abs(speed) > 1 ? requestAnimationFrame(advance) : 0;
  }

  function enter(folder: SVGGElement) {
    if (!enabled.matches) return;
    fold ??= rig(print);
    direction = folder.dataset.folder === 'local' ? 1 : -1;
    if (!frame) {
      previous = performance.now();
      frame = requestAnimationFrame(advance);
    }
  }

  for (const folder of print.querySelectorAll<SVGGElement>('[data-folder]')) {
    folder.addEventListener('pointerenter', (event) => {
      if (event.pointerType !== 'touch') enter(folder);
    });
    folder.addEventListener('pointerleave', () => { direction = 0; });
    if (folder.matches(':hover')) enter(folder);
  }

  enabled.addEventListener('change', () => {
    if (enabled.matches) return;
    cancelAnimationFrame(frame);
    frame = direction = speed = progress = 0;
    fold?.(0);
    flow.style.removeProperty('--pressure');
  });
}
