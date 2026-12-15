// The native radio group owns selection, tab order and arrow keys. Gestures
// and shortcuts on the preview select the same radios without moving the page.
export function enablePaneLayouts(panel: HTMLElement) {
  const layouts = Array.from(panel.querySelectorAll<HTMLInputElement>('input[name="layout"]'));

  function step(direction: number) {
    const current = layouts.findIndex(layout => layout.checked);
    const next = layouts[(current + direction + layouts.length) % layouts.length]!;
    const focused = document.activeElement;
    next.click();
    if (focused?.matches('.enlarge') && panel.contains(focused)) {
      panel.querySelector<HTMLElement>(`#${next.value} .enlarge`)?.focus({ preventScroll: true });
    } else if (focused === panel || focused === layouts[current]) {
      next.focus({ preventScroll: true });
    }
  }

  panel.addEventListener('keydown', event => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.target !== panel && !(event.target as Element).matches('.enlarge')) return;
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    if (panel.querySelector(':popover-open')) return;
    event.preventDefault();
    step(event.key === 'ArrowRight' ? 1 : -1);
  });

  let start: PointerEvent | undefined;
  let swiped = false;

  panel.addEventListener('pointerdown', event => {
    start = undefined;
    swiped = false;
    if (!event.isPrimary || event.button !== 0 || panel.querySelector(':popover-open')) return;
    const target = event.target as Element;
    if (event.pointerType === 'mouse' && !target.closest('.enlarge, .layouts')) return;
    start = event;
    if (event.pointerType === 'mouse') target.setPointerCapture(event.pointerId);
  });
  panel.addEventListener('pointercancel', () => { start = undefined; });
  panel.addEventListener('pointerup', event => {
    if (!start || start.pointerId !== event.pointerId) return;
    const dx = event.clientX - start.clientX;
    const dy = event.clientY - start.clientY;
    start = undefined;
    if (Math.abs(dx) < 40 || Math.abs(dx) < Math.abs(dy) * 1.5) return;
    swiped = true;
    step(dx < 0 ? 1 : -1);
  });

  // A swipe on the screenshot must not also open the full-size image.
  panel.addEventListener('dragstart', event => {
    if (start) event.preventDefault();
  });
  panel.addEventListener('click', event => {
    if (!swiped || event.detail === 0) return;
    event.preventDefault();
    event.stopPropagation();
  }, true);

  // A trackpad delivers a burst of wheel events, including momentum.
  let lastWheel = 0;
  let distance = 0;
  panel.addEventListener('wheel', event => {
    if (event.ctrlKey || event.shiftKey || panel.querySelector(':popover-open')) return;
    if (Math.abs(event.deltaX) <= Math.abs(event.deltaY) * 1.5) return;
    event.preventDefault();
    if (event.timeStamp - lastWheel > 180) distance = 0;
    lastWheel = event.timeStamp;
    if (Math.abs(distance) >= 48) return;
    distance += event.deltaX;
    if (Math.abs(distance) >= 48) step(Math.sign(distance));
  }, { passive: false });
}
