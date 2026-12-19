import { useQuery } from '@tanstack/react-query';
import {
  memo,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
  type SyntheticEvent,
} from 'react';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { TextField } from '../../components/fields';
import { ipc } from '../../services/ipc';
import { parseAnsi } from './ansi';
import { appendBatch, emptyLog, type LogBuffer } from './logBuffer';

const MAX_LINES = 5_000;
/** Removing lines moves the text, so more are kept while the user reads older ones. */
const MAX_LINES_READING = 20_000;
/** How close to the end still counts as following the output. */
const END_TOLERANCE = 24;

export function LogViewer({ serviceId }: { serviceId: string }) {
  const [input, setInput] = useState('');
  // The number makes it possible to search for the same text again later.
  const [search, setSearch] = useState({ text: '', attempt: 0 });

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    setSearch(({ attempt }) => ({ text: input.trim(), attempt: attempt + 1 }));
  };
  return (
    <div className="flex min-h-64 flex-1 flex-col">
      <div className="mb-2 flex items-end justify-between gap-4">
        <h2 className="font-medium">Output</h2>
        <form onSubmit={submit} className="flex items-end gap-2">
          <TextField
            label="Find lines that contain"
            value={input}
            onChange={(event) => setInput(event.target.value)}
          />
          <Button type="submit">Find</Button>
          {search.text && (
            <Button
              onClick={() => {
                setSearch({ text: '', attempt: 0 });
                setInput('');
              }}
            >
              Show all
            </Button>
          )}
        </form>
      </div>
      {search.text ? (
        <SearchResult key={search.attempt} serviceId={serviceId} text={search.text} />
      ) : (
        <LiveOutput key={serviceId} serviceId={serviceId} />
      )}
    </div>
  );
}

function LiveOutput({ serviceId }: { serviceId: string }) {
  const [log, setLog] = useState<LogBuffer>(emptyLog);
  const [error, setError] = useState<Error | null>(null);
  const [isFollowing, setIsFollowing] = useState(true);
  const following = useRef(true);
  const output = useRef<HTMLDivElement>(null);

  useEffect(
    () =>
      ipc.followLog(
        serviceId,
        (batch) => {
          const maxLines = following.current ? MAX_LINES : MAX_LINES_READING;
          setLog((previous) => appendBatch(previous, batch, maxLines));
        },
        setError,
      ),
    [serviceId],
  );

  const scrollToEnd = () => {
    if (output.current) output.current.scrollTop = output.current.scrollHeight;
  };
  useLayoutEffect(() => {
    if (following.current) scrollToEnd();
  }, [log]);

  const onScroll = () => {
    const element = output.current;
    if (!element) return;
    const distance = element.scrollHeight - element.scrollTop - element.clientHeight;
    following.current = distance <= END_TOLERANCE;
    setIsFollowing(following.current);
  };

  if (error) return <ErrorNotice title="The output could not be loaded" error={error} />;
  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <Output elementRef={output} onScroll={onScroll} label="Output">
        {log.chunks.length === 0 && <p className="text-muted">No output yet.</p>}
        {log.chunks.map((chunk) => (
          <Lines key={chunk.key} lines={chunk.lines} />
        ))}
      </Output>
      {!isFollowing && (
        <div className="bg-panel absolute right-5 bottom-4 rounded-md">
          <Button
            onClick={() => {
              scrollToEnd();
              // The button disappears.
              output.current?.focus();
            }}
          >
            Go to the latest line
          </Button>
        </div>
      )}
    </div>
  );
}

function SearchResult({ serviceId, text }: { serviceId: string; text: string }) {
  const result = useQuery({
    queryKey: ['log-search', serviceId, text],
    queryFn: () => ipc.searchLog(serviceId, text),
    staleTime: 0,
    gcTime: 0,
  });
  if (result.isPending) return <p className="text-muted">Searching…</p>;
  if (result.isError) {
    return (
      <ErrorNotice
        title="The output could not be searched"
        error={result.error}
        onRetry={() => void result.refetch()}
      />
    );
  }
  const { lines, truncated } = result.data;
  return (
    <>
      <p role="status" className="text-muted mb-2">
        {truncated && 'Showing the latest '}
        {lines.length} {lines.length === 1 ? 'line contains' : 'lines contain'} “{text}”.
      </p>
      <Output label="Matching lines">
        <Lines lines={lines} />
      </Output>
    </>
  );
}

interface OutputProps {
  label: string;
  elementRef?: RefObject<HTMLDivElement | null>;
  onScroll?: () => void;
  children: React.ReactNode;
}

function Output({ label, elementRef, onScroll, children }: OutputProps) {
  return (
    <div
      ref={elementRef}
      onScroll={onScroll}
      role="region"
      aria-label={label}
      // Lets keyboard users scroll.
      tabIndex={0}
      className="border-line bg-panel min-h-0 flex-1 overflow-auto rounded-md border p-3 font-mono text-[13px] leading-5 select-text"
    >
      {children}
    </div>
  );
}

const Lines = memo(function Lines({ lines }: { lines: string[] }) {
  return lines.map((line, index) => (
    // An empty line needs some content to have a height.
    <div key={index} className="break-all whitespace-pre-wrap">
      {line === ''
        ? '\u00a0'
        : parseAnsi(line).map(({ text, className }, part) => (
            <span key={part} className={className}>
              {text}
            </span>
          ))}
    </div>
  ));
});
