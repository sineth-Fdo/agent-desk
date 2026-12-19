import { expect, test } from 'vitest';

import { parseAnsi } from './ansi';

const e = '\u001b';

test('splits a line by color and weight', () => {
  expect(parseAnsi(`plain ${e}[1;32mready${e}[0m in ${e}[2m5 ms${e}[22m!`)).toEqual([
    { text: 'plain ', className: '' },
    { text: 'ready', className: 'ansi-green font-bold' },
    { text: ' in ', className: '' },
    { text: '5 ms', className: 'opacity-70' },
    { text: '!', className: '' },
  ]);
});

test('bright colors look like normal ones, and the default color ends them', () => {
  expect(parseAnsi(`${e}[91mred${e}[39mplain`)).toEqual([
    { text: 'red', className: 'ansi-red' },
    { text: 'plain', className: '' },
  ]);
});

test('parameters of extended colors are not read as codes', () => {
  // 31 and 1 would otherwise be red and bold.
  expect(parseAnsi(`${e}[38;5;31ma${e}[48;2;1;31;1mb`)).toEqual([
    { text: 'a', className: '' },
    { text: 'b', className: '' },
  ]);
});

test('other sequences are removed and text that only looks like HTML stays text', () => {
  const line = `${e}[2J${e}[?25l${e}]8;;http://x${e}\\<b>link</b>${e}]0;title\u0007${e}7 end${e}`;
  expect(
    parseAnsi(line)
      .map(({ text }) => text)
      .join(''),
  ).toBe('<b>link</b> end');
});
