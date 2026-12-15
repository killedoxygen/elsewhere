import type { bend } from '@/lib/transfer-geometry';

export type Strand = {
  path: string;
  bend: ReturnType<typeof bend>;
  colors: [number, string][];
  dash: number;
  phase: number;
  weight: number;
  period: number;
};

export type FlowEvent =
  | { visible: boolean }
  | { open: number; direction: number }
  | { width: number; height: number; span: number };

export function painter(canvas: HTMLCanvasElement | OffscreenCanvas, paths: Strand[]) {
  const ctx = canvas.getContext('2d');
  if (!ctx) return () => {};
  const paints = new Map<Strand['colors'], CanvasGradient>();
  const strips = paths.map(strip => {
    let color = paints.get(strip.colors);
    if (!color) {
      color = ctx.createLinearGradient(0, 0, 1800, 0);
      for (const [offset, hex] of strip.colors) color.addColorStop(offset, hex);
      paints.set(strip.colors, color);
    }
    return { ...strip, path: new Path2D(strip.path), dash: [strip.dash, 360 - strip.dash], color };
  });
  let visible = false, frame = 0, last = 0;
  let open = 0, target = 0, speed = 0;
  let width = 0, height = 0, span = 0;

  const draw = (now: number) => {
    frame = requestAnimationFrame(draw);
    const dt = last ? Math.min(64, now - last) : 0;
    // Sample the slow drift at 30 Hz and the faster push at up to 60 Hz.
    // Elapsed time sets the travel distance, independent of display refresh.
    if (last && dt < (target || Math.abs(speed) > 5 ? 16 : 32)) return;
    last = now;
    speed += (target - speed) * (1 - Math.exp(-dt / 320));
    // Both crops begin at x=450 in the print. On phones the canvas ends sooner.
    const sx = width / span, sy = height / 500;
    const amount = Math.abs(open);
    ctx.resetTransform();
    ctx.clearRect(0, 0, width, height);
    for (const strip of strips) {
      const { shear, local, remote } = strip.bend;
      const shift = open > 0 ? local : remote;
      ctx.setTransform(sx, sy * amount * shear, 0, sy * (1 - amount * .04), -450 * sx, sy * amount * shift);
      ctx.strokeStyle = strip.color;
      ctx.lineWidth = strip.weight * (1 + amount * .22);
      ctx.setLineDash(strip.dash);
      strip.phase = (strip.phase - dt / 1000 * (360 / strip.period + speed)) % 360;
      ctx.lineDashOffset = strip.phase;
      ctx.stroke(strip.path);
    }
  };

  return (event: FlowEvent) => {
    if ('open' in event) {
      open = event.open;
      target = event.direction ? event.direction * 112 - 45 : 0;
    } else if ('width' in event) {
      span = event.span;
      if (width === event.width && height === event.height) return;
      canvas.width = width = event.width;
      canvas.height = height = event.height;
      ctx.lineCap = 'round';
      last = 0;
    } else {
      visible = event.visible;
      if (!visible) {
        cancelAnimationFrame(frame);
        frame = last = speed = 0;
      }
    }
    if (visible && width && height && !frame) frame = requestAnimationFrame(draw);
  };
}
