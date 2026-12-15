import { watchVisibility } from './visibility';

const plane = document.querySelector<HTMLElement>('.depth__plane')!;
const enabled = matchMedia('(hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)');
let visible = false;
let frame = 0;
let x = 0;
let y = 0;

function move(event: PointerEvent) {
  if (event.pointerType === 'touch') return;
  x = event.clientX;
  y = event.clientY;
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    // Inheriting these from the root invalidates the entire hero SVG on every move.
    plane.style.setProperty('--nx', (x / innerWidth * 2 - 1).toFixed(3));
    plane.style.setProperty('--ny', (y / innerHeight * 2 - 1).toFixed(3));
  });
}

function sync() {
  if (visible && enabled.matches) {
    window.addEventListener('pointermove', move, { passive: true });
  } else {
    window.removeEventListener('pointermove', move);
    cancelAnimationFrame(frame);
    frame = 0;
    plane.style.removeProperty('--nx');
    plane.style.removeProperty('--ny');
  }
}

watchVisibility(document.querySelector('.depth')!, onscreen => {
  visible = onscreen;
  sync();
});
enabled.addEventListener('change', sync);
