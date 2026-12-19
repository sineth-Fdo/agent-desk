import type { LogBatch } from '../../types/generated/LogBatch';

/** Lines are rendered in chunks, so that a new line does not render all others again. */
export interface LogChunk {
  key: number;
  lines: string[];
}

export interface LogBuffer {
  chunks: LogChunk[];
  nextKey: number;
}

export const emptyLog: LogBuffer = { chunks: [], nextKey: 0 };

const CHUNK_LINES = 100;

/** Removes old chunks beyond `maxLines`. */
export function appendBatch(buffer: LogBuffer, batch: LogBatch, maxLines: number): LogBuffer {
  let { nextKey } = buffer;
  const chunks = batch.reset ? [] : [...buffer.chunks];
  const lines =
    batch.skipped > 0
      ? [`[AgentDesk: ${batch.skipped} lines are only in the log file]`, ...batch.lines]
      : batch.lines;

  let position = 0;
  while (position < lines.length) {
    const last = chunks.at(-1);
    const isOpen = last !== undefined && last.lines.length < CHUNK_LINES;
    const chunk = isOpen ? last : { key: nextKey++, lines: [] };
    if (isOpen) chunks.pop();
    const added = lines.slice(position, position + CHUNK_LINES - chunk.lines.length);
    chunks.push({ key: chunk.key, lines: [...chunk.lines, ...added] });
    position += added.length;
  }

  let total = chunks.reduce((sum, chunk) => sum + chunk.lines.length, 0);
  while (chunks.length > 1 && total > maxLines) total -= chunks.shift()?.lines.length ?? 0;
  return { chunks, nextKey };
}
