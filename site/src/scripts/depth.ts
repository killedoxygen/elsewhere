/**
 * Writes the pointer position to --nx and --ny (each from -1 to 1) so CSS can shift
 * what sits behind the wall. Only for real pointers, and never when motion is unwelcome.
 */
const fine = window.matchMedia('(hover: hover) and (pointer: fine)');
const still = window.matchMedia('(prefers-reduced-motion: reduce)');
const root = document.documentElement;

let x = 0;
let y = 0;
let queued = false;

function write(): void {
  queued = false;
  if (still.matches) return;
  root.style.setProperty('--nx', x.toFixed(3));
  root.style.setProperty('--ny', y.toFixed(3));
}

still.addEventListener('change', () => {
  root.style.removeProperty('--nx');
  root.style.removeProperty('--ny');
});

window.addEventListener(
  'pointermove',
  (event) => {
    if (!fine.matches || still.matches || event.pointerType === 'touch') return;
    x = (event.clientX / window.innerWidth) * 2 - 1;
    y = (event.clientY / window.innerHeight) * 2 - 1;
    if (queued) return;
    queued = true;
    requestAnimationFrame(write);
  },
  { passive: true },
);
