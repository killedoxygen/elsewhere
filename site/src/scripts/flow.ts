import { bend } from '@/lib/transfer-geometry';
import { painter, type FlowEvent, type Strand } from './highlights';

// Read from the actual print so the moving ink never needs a second set of paths.
function strands(print: HTMLElement): Strand[] {
  const paints = new Map<string, Strand['colors']>();
  return Array.from(print.querySelectorAll<SVGPathElement>('[data-glint]'), path => {
    const [ink, dash, phase, weight, period] = path.dataset.glint!.split(' ');
    const id = `#${ink}-glint`;
    if (!paints.has(id)) {
      const stops = print.querySelectorAll<SVGStopElement>(`${id} stop`);
      // Fade the moving light into the paper at both ends.
      paints.set(id, Array.from(stops, (stop, i) => [
        Number(stop.getAttribute('offset')),
        stop.getAttribute('stop-color')! + (i === 0 || i === stops.length - 1 ? '00' : ''),
      ]));
    }
    return {
      path: path.getAttribute('d')!,
      bend: bend(Number(path.closest<SVGElement>('[data-fold]')!.dataset.fold)),
      dash: Number(dash), phase: Number(phase), weight: Number(weight), period: Number(period),
      colors: paints.get(id)!,
    };
  });
}

export function createFlow(print: HTMLElement) {
  let canvas = print.querySelector<HTMLCanvasElement>('.flow')!;
  let send: ((event: FlowEvent) => void) | undefined;
  let visible = false;
  let open = 0;
  let direction = 0;
  const resize = new ResizeObserver(([entry]) => {
    const rect = entry!.contentRect;
    // Keep the overlay sharp on retina screens and bound its backing store on zoom.
    if (!rect.width || !rect.height) return;
    const printWidth = print.getBoundingClientRect().width;
    const scale = Math.min(devicePixelRatio, 5760 / printWidth);
    send?.({
      width: Math.round(rect.width * scale), height: Math.round(rect.height * scale),
      span: 1800 * rect.width / printWidth,
    });
  });

  function start() {
    const paths = strands(print);
    let worker: Worker | undefined;
    function fallback() {
      if (worker) {
        worker.terminate();
        resize.disconnect();
        // A transferred canvas cannot acquire a main-thread drawing context.
        const replacement = canvas.cloneNode() as HTMLCanvasElement;
        canvas.replaceWith(replacement);
        canvas = replacement;
      }
      send = painter(canvas, paths);
      send({ visible });
      send({ open, direction });
      resize.observe(canvas);
    }
    if (!canvas.transferControlToOffscreen || typeof Worker === 'undefined') return fallback();
    try {
      worker = new Worker(new URL('./flow.worker.ts', import.meta.url), { type: 'module' });
      worker.onerror = fallback;
      const surface = canvas.transferControlToOffscreen();
      worker.postMessage({ surface, paths }, [surface]);
      send = event => worker!.postMessage(event);
      resize.observe(canvas);
    } catch {
      fallback();
    }
  }

  return {
    enable(active: boolean) {
      visible = active;
      canvas.toggleAttribute('data-paused', !active);
      if (active && !send) start();
      send?.({ visible });
    },
    move(amount: number, target: number) {
      open = amount;
      direction = target;
      send?.({ open, direction });
    },
  };
}
