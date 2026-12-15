/** Keep motion local to the part of the page the visitor can actually see. */
export function watchVisibility(element: Element, apply: (visible: boolean) => void) {
  let onscreen = false;
  let active: boolean | undefined;
  function update() {
    const visible = onscreen && !document.hidden && !document.querySelector(':is(dialog[open], :popover-open)');
    if (active === visible) return;
    active = visible;
    apply(visible);
  }

  new IntersectionObserver(entries => {
    onscreen = entries.at(-1)!.isIntersecting;
    update();
  }).observe(element);
  document.addEventListener('visibilitychange', update);
  // The installation dialog and enlarged screenshots can cover either effect.
  document.addEventListener('toggle', update, true);
}
