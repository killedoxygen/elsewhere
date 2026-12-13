const packages = Array.from(document.querySelectorAll<HTMLElement>('.builds__choice'));
const systems = document.querySelectorAll<HTMLAnchorElement>('.builds__systems a');
const details = document.querySelectorAll<HTMLElement>('.builds__head [data-for]');
const formats = document.querySelectorAll<HTMLAnchorElement>('.builds__formats a');

function reflectPackage() {
  const active = packages.find((item) => `#${item.id}` === location.hash)
    ?? packages.find((item) => item.dataset.primary === document.documentElement.dataset.os);
  if (!active) return;

  for (const item of packages) item.toggleAttribute('data-selected', item === active);
  for (const link of systems) {
    if (link.dataset.system === active.dataset.system) link.setAttribute('aria-current', 'true');
    else link.removeAttribute('aria-current');
  }
  for (const item of details) item.hidden = item.dataset.for !== active.dataset.system;
  for (const link of formats) {
    if (link.hash === `#${active.id}`) link.setAttribute('aria-current', 'location');
    else link.removeAttribute('aria-current');
  }
}

// Keep the picker in place. External shortcuts still use native fragment
// navigation so the next Tab lands on the requested file.
for (const link of document.querySelectorAll<HTMLAnchorElement>('.builds__head a')) {
  link.addEventListener('click', (event) => {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
    event.preventDefault();
    history.replaceState(history.state, '', link.hash);
    reflectPackage();
  });
}

reflectPackage();
// A keyboard jump focuses its fragment before the browser fires hashchange.
for (const item of packages) item.addEventListener('focus', reflectPackage);
window.addEventListener('hashchange', reflectPackage);
