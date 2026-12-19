import { expect, test } from 'vitest';

import type { LogBatch } from '../../types/generated/LogBatch';
import { appendBatch, emptyLog, type LogBuffer } from './logBuffer';

const batch = (lines: string[], changes: Partial<LogBatch> = {}): LogBatch => ({
  reset: false,
  skipped: 0,
  first: 0,
  lines,
  ...changes,
});
const numbered = (from: number, to: number) =>
  Array.from({ length: to - from }, (_, index) => String(from + index));
const linesOf = (buffer: LogBuffer) => buffer.chunks.flatMap(({ lines }) => lines);

test('keeps the order and does not touch complete chunks', () => {
  const first = appendBatch(emptyLog, batch(numbered(0, 150)), 1000);
  const second = appendBatch(first, batch(numbered(150, 260)), 1000);
  expect(linesOf(second)).toEqual(numbered(0, 260));
  expect(second.chunks[0]).toBe(first.chunks[0]);
  expect(new Set(second.chunks.map(({ key }) => key)).size).toBe(3);
  // The chunk that was still open keeps its key, so it is updated and not replaced.
  expect(second.chunks[1]?.key).toBe(first.chunks[1]?.key);
  expect(linesOf(first)).toHaveLength(150);
});

test('removes the oldest lines', () => {
  const buffer = appendBatch(emptyLog, batch(numbered(0, 500)), 200);
  expect(linesOf(buffer)).toEqual(numbered(300, 500));
});

test('a new run replaces the old one, and missing lines are mentioned', () => {
  const old = appendBatch(emptyLog, batch(['old']), 100);
  expect(linesOf(appendBatch(old, batch([], { reset: true }), 100))).toEqual([]);
  const next = appendBatch(old, batch(['new'], { reset: true, skipped: 3 }), 100);
  expect(linesOf(next)).toEqual(['[AgentDesk: 3 lines are only in the log file]', 'new']);
});
