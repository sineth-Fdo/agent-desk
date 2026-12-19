export interface Segment {
  text: string;
  className: string;
}

const colors = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white'];

interface Style {
  color: string;
  bold: boolean;
  dim: boolean;
}
const plain: Style = { color: '', bold: false, dim: false };

// A control sequence such as a color, a title or link that ends with BEL or ST, or any other
// two-character sequence.
const escapes =
  // eslint-disable-next-line no-control-regex
  /\u001b(?:\[([0-?]*)[ -/]*([@-~])|\][^\u0007\u001b]*(?:\u0007|\u001b\\)?|[^[\]]?)/g;

/**
 * Splits a line of terminal output into parts with the same style. Supports the 16 standard colors,
 * bold and dim. All other sequences are removed.
 */
export function parseAnsi(line: string): Segment[] {
  const segments: Segment[] = [];
  let style = plain;
  let position = 0;
  const add = (text: string) => {
    if (text) segments.push({ text, className: toClassName(style) });
  };
  for (const match of line.matchAll(escapes)) {
    add(line.slice(position, match.index));
    position = match.index + match[0].length;
    if (match[2] === 'm') style = apply(style, match[1] ?? '');
  }
  add(line.slice(position));
  return segments;
}

function apply(style: Style, parameters: string): Style {
  const codes = parameters.split(/[;:]/).map(Number);
  let next = style;
  for (let index = 0; index < codes.length; index += 1) {
    const code = codes[index] ?? 0;
    if (code === 0) next = plain;
    else if (code === 1) next = { ...next, bold: true };
    else if (code === 2) next = { ...next, dim: true };
    else if (code === 22) next = { ...next, bold: false, dim: false };
    else if (code === 39) next = { ...next, color: '' };
    else if (code >= 30 && code <= 37) next = { ...next, color: colors[code - 30] ?? '' };
    else if (code >= 90 && code <= 97) next = { ...next, color: colors[code - 90] ?? '' };
    // Extended colors have parameters of their own, which must not be read as codes.
    else if (code === 38 || code === 48) index += codes[index + 1] === 5 ? 2 : 4;
  }
  return next;
}

function toClassName({ color, bold, dim }: Style): string {
  return [color && `ansi-${color}`, bold && 'font-bold', dim && 'opacity-70']
    .filter(Boolean)
    .join(' ');
}
