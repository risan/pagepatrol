/** Where the window breaks: a line from its top edge to its right edge, seen from its upper right corner. In units. */
export const CRACK: [number, number][] = [
  [-1.5, 0], [-1.24, -0.2], [-1.32, -0.41], [-1.0, -0.49], [-0.87, -0.78], [-0.57, -0.7], [-0.38, -0.97], [-0.17, -0.88], [0, -1.03],
];

/** The window without its corner, as a CSS shape. It goes past the edges, so that the shadow stays. */
export function brokenShape(unit: number) {
  const line = CRACK.map(([x, y]) => `calc(100% ${x < 0 ? '-' : '+'} ${Math.abs(x * unit)}px) ${-y * unit}px`);
  const end = -CRACK.at(-1)![1] * unit;
  return `polygon(-80px -80px, calc(100% - ${-CRACK[0][0] * unit}px) -80px, ${line.join(', ')}, calc(100% + 80px) ${end}px, calc(100% + 80px) calc(100% + 120px), -80px calc(100% + 120px))`;
}
