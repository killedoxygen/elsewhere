import { bend, displacement, grain, rowAt, sheets } from '@/lib/transfer-geometry';
import { watchVisibility } from './visibility';
import { createFlow } from './flow';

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
  const ribbons = Array.from(print.querySelectorAll<SVGElement>('[data-fold]'), element => ({
    element, ...bend(Number(element.dataset.fold)),
  }));

  return (open: number) => {
    local(Math.max(0, open));
    remote(Math.max(0, -open));
    const a = Math.abs(open);
    for (const ribbon of ribbons) {
      const { element, shear } = ribbon;
      if (!open) element.removeAttribute('transform');
      else {
        const shift = open > 0 ? ribbon.local : ribbon.remote;
        element.setAttribute('transform', `matrix(1 ${a * shear} 0 ${1 - a * .04} 0 ${a * shift})`);
      }
    }
  };
}

export function animateTransfer(print: HTMLElement): void {
  const motion = matchMedia('(prefers-reduced-motion: no-preference)');
  const pointer = matchMedia('(hover: hover) and (pointer: fine)');
  const flow = createFlow(print);
  let fold: ReturnType<typeof rig> | undefined;
  let progress = 0;
  let drawn = 0;
  let minStep = 0;
  let direction = 0;
  let previous = 0;
  let frame = 0;
  let visible = false;

  function advance(now: number): void {
    const dt = Math.min(50, Math.max(0, now - previous));
    previous = now;
    // A single signed position passes through closed when switching sides.
    const switching = progress * direction < 0;
    const step = dt / (switching ? 360 : direction ? 760 : 820);
    progress = Math.abs(direction - progress) <= step ? direction : progress + Math.sign(direction - progress) * step;
    const open = progress * Math.abs(progress) * (3 - 2 * Math.abs(progress));
    // At either end of the ease, several frames can describe the same
    // fraction of a pixel. Advance time but only repaint a visible change.
    if (progress === direction || Math.abs(drawn - open) >= minStep) {
      if (drawn !== open) fold?.(open);
      drawn = open;
      flow.move(open, direction);
    }

    if (progress === direction) {
      frame = 0;
      print.removeAttribute('data-turning');
    } else frame = requestAnimationFrame(advance);
  }

  function aim(side: number) {
    if (direction === side) return;
    direction = side;
    flow.move(drawn, direction);
    if (!frame) {
      // The tip of the cover travels about 40 units in the 1800-unit print.
      minStep = .6 * 1800 / (40 * Math.max(1, print.clientWidth));
      print.setAttribute('data-turning', '');
      previous = performance.now();
      frame = requestAnimationFrame(advance);
    }
  }

  function enter(folder: SVGGElement) {
    if (!visible || !motion.matches || !pointer.matches) return;
    fold ??= rig(print);
    aim(folder.dataset.folder === 'local' ? 1 : -1);
  }

  const folders = print.querySelectorAll<SVGGElement>('[data-folder]');
  for (const folder of folders) {
    folder.addEventListener('pointerenter', (event) => {
      if (event.pointerType !== 'touch') enter(folder);
    });
    folder.addEventListener('pointerleave', () => aim(0));
  }

  function sync() {
    const active = visible && motion.matches;
    flow.enable(active);
    if (active && pointer.matches) {
      for (const folder of folders) if (folder.matches(':hover')) enter(folder);
      return;
    }
    cancelAnimationFrame(frame);
    if (drawn) fold?.(0);
    frame = direction = drawn = progress = 0;
    flow.move(0, 0);
    print.removeAttribute('data-turning');
  }

  watchVisibility(print, onscreen => {
    visible = onscreen;
    sync();
  });
  pointer.addEventListener('change', sync);
  motion.addEventListener('change', sync);
}
