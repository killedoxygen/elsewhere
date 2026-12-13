// The first and last stops match the layers of folder-window.svg. The
// middle stops change sides at the narrow gap between the two panels.
const tones = {
  page:   ['f62944', 'ff7e67', 'ffdebc', '3c1019', '150a0c'],
  back:   ['f32340', 'ff7971', 'ffccaa', '320d10', '0b0909'],
  board:  ['f93146', 'ff524e', 'ffac85', '13070a', '0b0909'],
  fold:   ['cb1629', 'fc4549', 'ff936c', '170507', '0c090a'],
  shadow: ['a50d29', '950f22', 'c42c39', '801226', '710f20'],
  glint:  ['ff735f', 'ffac81', 'ffecd0', '390d16', '4c0c14'],
};

// Each layer keeps its own colour until the fibres clear its torn edge.
const layers = {
  vellum: ['ff9d86', '281011', 463, tones.back],
  paper:  ['ffbfa1', '250f14', 492, tones.page],
  face:   ['ffd6b9', '0b0809', 537, tones.page],
  ink:    ['25080e', 'f7394c', 472, tones.shadow],
  lip:    ['ef3949', 'a41024', 557, tones.board],
  board:  ['cd2738', '100b0b', 524, tones.board],
  flap:   ['ab1528', '150c0d', 508, tones.board],
  spine:  ['8c0f1f', '180c0e', 505, tones.fold],
  hinge:  ['580814', '11080b', 493, tones.fold],
} as const;

// Vertical spans at x=365 in the original drawing. A strip must stay inside
// one sheet, including the narrow ink lines between adjacent sheets.
export const bands: ReadonlyArray<readonly [number, number, keyof typeof layers]> = [
  [59, 101, 'vellum'],
  [101, 103.5, 'ink'],
  [103.5, 151, 'paper'],
  [151, 153.5, 'ink'],
  [153.5, 213.5, 'face'],
  [213.5, 216, 'ink'],
  [216, 220, 'lip'],
  [220, 277, 'board'],
  [277, 335, 'flap'],
  [335, 381, 'spine'],
  [381, 411, 'hinge'],
];

export function gradients(highlightsOnly = false): string {
  return Object.entries(layers).map(([name, [local, remote, edge, solid]]) => {
    const swatches = highlightsOnly ? { glint: tones.glint } : { solid, shadow: tones.shadow, glint: tones.glint };
    return Object.entries(swatches).map(([tone, colours]) => {
      const fade = tone === 'shadow' ? 59 : 94;
      const stops = [edge, edge + fade, 735, 861, 866, 1065, 1800 - edge];
      const paint = [local, ...colours, remote].map((colour, i) => {
        // Moving light fades into the paper at both ends of a strand.
        const hidden = highlightsOnly && (i === 0 || i === stops.length - 1);
        const offset = (stops[i]! / 1800).toFixed(4);
        return `<stop offset="${offset}" stop-color="#${colour}"${hidden ? ' stop-opacity="0"' : ''}/>`;
      });
      return `<linearGradient id="${highlightsOnly ? 'moving-' : ''}${name}-${tone}" gradientUnits="userSpaceOnUse" x2="1800">${paint.join('')}</linearGradient>`;
    }).join('\n');
  }).join('\n');
}
